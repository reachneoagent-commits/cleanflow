//! Every screen's commands. Scans only look; `remove` and `put_back` are the file changes.

use objc2_app_kit::NSRunningApplication;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{jobs, safety};

type Out<T> = Result<T, String>;

/// Paths the last scans showed. Nothing outside these lists can be removed.
#[derive(Default)]
pub struct Seen(Mutex<HashMap<String, (Instant, HashSet<PathBuf>)>>);

const FRESH: Duration = Duration::from_secs(30 * 60);

#[derive(Serialize)]
pub struct Item {
    path: String,
    name: String,
    group: String,
    size: u64,
    /// safe, check or keep
    advice: &'static str,
    why: String,
    checked: bool,
}

#[derive(Serialize, Deserialize, Clone)]
pub struct Settings {
    pub never: Vec<String>,
    /// GPU and memory beside the menu bar icon.
    #[serde(default = "on")]
    pub meter: bool,
}

fn on() -> bool {
    true
}

impl Default for Settings {
    fn default() -> Self {
        Settings { never: Vec::new(), meter: true }
    }
}

fn home() -> Out<PathBuf> {
    std::env::var_os("HOME").map(PathBuf::from).ok_or_else(|| "no home folder".into())
}

fn data_dir(app: &AppHandle) -> Out<PathBuf> {
    let dir = app.path().app_data_dir().map_err(|e| e.to_string())?;
    std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
    Ok(dir)
}

fn settings_of(app: &AppHandle) -> Out<Settings> {
    match std::fs::read_to_string(data_dir(app)?.join("settings.json")) {
        Ok(text) => serde_json::from_str(&text).map_err(|e| format!("settings file is damaged: {e}")),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Settings::default()),
        Err(e) => Err(e.to_string()),
    }
}

pub fn meter_on(app: &AppHandle) -> bool {
    settings_of(app).is_ok_and(|s| s.meter)
}

fn never_of(settings: &Settings, home: &Path) -> Vec<PathBuf> {
    settings.never.iter().map(|p| match p.strip_prefix("~/") {
        Some(rest) => home.join(rest),
        None => PathBuf::from(p),
    }).collect()
}

#[tauri::command]
pub fn settings_get(app: AppHandle) -> Out<Settings> {
    settings_of(&app)
}

#[tauri::command]
pub fn settings_set(app: AppHandle, settings: Settings) -> Out<()> {
    let text = serde_json::to_string_pretty(&settings).map_err(|e| e.to_string())?;
    std::fs::write(data_dir(&app)?.join("settings.json"), text).map_err(|e| e.to_string())
}

/// Apps started from Finder get a bare PATH, so the usual tool folders are added back.
fn command(program: &str) -> Command {
    let mut c = Command::new(program);
    let home = std::env::var("HOME").unwrap_or_default();
    c.env("PATH", format!("/opt/homebrew/bin:/usr/local/bin:{home}/.local/bin:/usr/bin:/bin:/usr/sbin:/sbin"))
        .env("NO_COLOR", "1")
        .env("TERM", "dumb")
        .env("HOMEBREW_NO_AUTO_UPDATE", "1")
        .stdin(Stdio::null());
    c
}

fn output(mut c: Command) -> Out<String> {
    let out = jobs::output(&mut c)?;
    let text = String::from_utf8_lossy(&out.stdout).into_owned();
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_string();
        return Err(if err.is_empty() { text.trim().to_string() } else { err });
    }
    Ok(text)
}

/// What a long task is doing right now, for the screen that is waiting on it.
#[derive(Serialize, Clone)]
struct Progress<'a> {
    task: &'a str,
    step: &'a str,
    done: usize,
    total: usize,
    detail: &'a str,
}

fn tell(app: &AppHandle, task: &str, step: &str, done: usize, total: usize, detail: &str) {
    let _ = app.emit("progress", Progress { task, step, done, total, detail });
}

/// Drops terminal colour codes.
fn plain(line: &str) -> String {
    let mut out = String::new();
    let mut code = false;
    for c in line.chars() {
        match c {
            '\u{1b}' => code = true,
            _ if code => code = !c.is_ascii_alphabetic(),
            '\r' => out.clear(),
            _ => out.push(c),
        }
    }
    out.trim().to_string()
}

/// Like `output`, but hands each line over as it arrives.
fn stream(mut c: Command, mut line: impl FnMut(&str)) -> Out<String> {
    let (mut child, _running) = jobs::spawn(c.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped()))?;
    // Read errors on their own thread, so a chatty task can never stall.
    let mut stderr = child.stderr.take().ok_or("no error stream")?;
    let errors = std::thread::spawn(move || {
        let mut text = Vec::new();
        let _ = stderr.read_to_end(&mut text);
        String::from_utf8_lossy(&text).trim().to_string()
    });
    let mut reader = BufReader::new(child.stdout.take().ok_or("no output stream")?);
    let (mut text, mut raw) = (String::new(), Vec::new());
    while reader.read_until(b'\n', &mut raw).map_err(|e| e.to_string())? > 0 {
        let part = String::from_utf8_lossy(&raw).into_owned();
        line(part.trim_end_matches('\n'));
        text.push_str(&part);
        raw.clear();
    }
    let status = child.wait().map_err(|e| e.to_string())?;
    let err = errors.join().unwrap_or_default();
    if !status.success() {
        return Err(if err.is_empty() { text.trim().to_string() } else { err });
    }
    Ok(text)
}

/// The engine shipped inside the app; a source checkout in development.
fn engine(app: &AppHandle) -> Out<PathBuf> {
    let packaged = app.path().resource_dir().map_err(|e| e.to_string())?.join("engine");
    if packaged.join("adapter.sh").is_file() {
        return Ok(packaged);
    }
    Ok(Path::new(env!("CARGO_MANIFEST_DIR")).join("../engine"))
}

fn adapter(app: &AppHandle, args: &[&str]) -> Out<String> {
    let mut c = command("/bin/bash");
    c.arg(engine(app)?.join("adapter.sh")).args(args);
    output(c)
}

/// The adapter's own rows; the engine's chatter is ignored.
fn rows(text: &str) -> impl Iterator<Item = Vec<&str>> {
    text.lines().filter_map(|l| l.strip_prefix("CF\t")).map(|l| l.split('\t').collect())
}

async fn blocking<T: Send + 'static>(work: impl FnOnce() -> Out<T> + Send + 'static) -> Out<T> {
    tauri::async_runtime::spawn_blocking(work).await.map_err(|e| e.to_string())?
}

/// A look the person can cancel by its task name.
async fn looking<T: Send + 'static>(task: &str, work: impl FnOnce() -> Out<T> + Send + 'static) -> Out<T> {
    let job = jobs::start(task);
    blocking(move || jobs::run(job, work)).await
}

fn file_name(path: &str) -> String {
    path.rsplit('/').next().unwrap_or(path).to_string()
}

fn short(path: &str, home: &Path) -> String {
    match Path::new(path).strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.to_string(),
    }
}

/// Size on disk of a file or folder, without following links.
fn size_of(path: &Path) -> u64 {
    use std::os::unix::fs::MetadataExt;
    if jobs::stopped() {
        return 0;
    }
    let Ok(meta) = path.symlink_metadata() else { return 0 };
    let mut total = meta.blocks() * 512;
    if meta.is_dir() {
        if let Ok(entries) = std::fs::read_dir(path) {
            total += entries.flatten().map(|e| size_of(&e.path())).sum::<u64>();
        }
    }
    total
}

fn decimal(size: &str) -> u64 {
    let cut = size.find(|c: char| !c.is_ascii_digit() && c != '.').unwrap_or(size.len());
    let n: f64 = size[..cut].parse().unwrap_or(0.0);
    let unit = size[cut..].trim_start();
    let times = if unit.starts_with('G') { 1e9 } else if unit.starts_with('M') { 1e6 } else if unit.starts_with('K') { 1e3 } else { 1.0 };
    (n * times) as u64
}

/// Reads the engine's preview list: `=== Section ===` headings and `path  # size` rows.
pub fn parse_clean_list(text: &str) -> Vec<(String, String, u64)> {
    let mut group = String::from("Other");
    let mut found = Vec::new();
    for line in text.lines() {
        if let Some(name) = line.strip_prefix("=== ").and_then(|l| l.strip_suffix(" ===")) {
            group = name.to_string();
        } else if line.starts_with('/') {
            let Some((path, note)) = line.rsplit_once("  # ") else { continue };
            found.push((path.to_string(), group.clone(), decimal(note)));
        }
    }
    found
}

fn advice(path: &str) -> (&'static str, &'static str) {
    const CHECK: &[(&str, &str)] = &[
        ("/Service Worker", "Offline data of web apps. Sites download it again."),
        ("/Application Support/", "Sits among app data. Read the path first."),
        ("/Group Containers/", "Shared app data folder. Read the path first."),
        ("/DerivedData", "Xcode rebuilds it. The next build is slower."),
        ("/Homebrew", "Old downloads and versions, so no rolling back."),
        ("/go/pkg", "Code libraries. Downloaded again on the next build."),
        ("/.cargo", "Code libraries. Downloaded again on the next build."),
        ("/huggingface", "AI models. Downloading them again can take a long time."),
    ];
    match CHECK.iter().find(|(key, _)| path.contains(key)) {
        Some((_, why)) => ("check", why),
        None => ("safe", "Cache or log. It is rebuilt when needed."),
    }
}

fn finish(app: &AppHandle, seen: &Seen, kind: &str, home: &Path, never: &[PathBuf], mut items: Vec<Item>) -> Vec<Item> {
    let total = items.len();
    let mut told = Instant::now();
    for (n, item) in items.iter_mut().enumerate() {
        if jobs::stopped() {
            return Vec::new();
        }
        if n == 0 || told.elapsed() > Duration::from_millis(150) {
            tell(app, kind, "Checking what is safe to remove", n, total, &short(&item.path, home));
            told = Instant::now();
        }
        if let Err(why) = safety::check(Path::new(&item.path), home, never) {
            item.advice = "keep";
            item.why = format!("Cleanflow will not remove it: {why}.");
            item.checked = false;
        }
    }
    items.sort_by(|a, b| b.size.cmp(&a.size));
    let allowed = items.iter().filter(|i| i.advice != "keep").map(|i| PathBuf::from(&i.path)).collect();
    if !jobs::stopped() {
        seen.0.lock().unwrap().insert(kind.to_string(), (Instant::now(), allowed));
    }
    items
}

fn scan_clean(app: &AppHandle, home: &Path) -> Out<Vec<Item>> {
    let list = home.join(".config/mole/clean-list.txt");
    let started = SystemTime::now() - Duration::from_secs(2);
    let mut c = command("/bin/bash");
    c.arg(engine(app)?.join("bin/clean.sh")).arg("--dry-run");
    // A source checkout keeps the engine at the repository root.
    if !engine(app)?.join("bin/clean.sh").is_file() {
        c = command("/bin/bash");
        c.arg(engine(app)?.join("../../bin/clean.sh")).arg("--dry-run");
    }
    // The engine heads each part with an arrow. An Apple silicon Mac without extra drives or admin rights has 14.
    const PARTS: usize = 14;
    let (mut part, mut name) = (0, String::from("Getting ready"));
    stream(c, |raw| {
        let text = plain(raw);
        if let Some(next) = text.strip_prefix("\u{27a4} ") {
            part = (part + 1).min(PARTS);
            name = next.to_string();
            tell(app, "clean", &name, part, PARTS, "");
        } else if !text.is_empty() {
            tell(app, "clean", &name, part, PARTS, &text);
        }
    })?;
    let fresh = list.metadata().and_then(|m| m.modified()).is_ok_and(|t| t >= started);
    if !fresh {
        return Err("The engine did not write a new preview, so there is nothing to show.".into());
    }
    let text = std::fs::read_to_string(&list).map_err(|e| e.to_string())?;
    Ok(parse_clean_list(&text).into_iter().filter(|(p, ..)| Path::new(p).symlink_metadata().is_ok()).map(|(path, group, size)| {
        let (advice, why) = advice(&path);
        Item { name: file_name(&path), group, size, advice, why: why.into(), checked: advice == "safe", path }
    }).collect())
}

fn scan_purge(app: &AppHandle) -> Out<Vec<Item>> {
    let text = adapter(app, &["purge-scan"])?;
    Ok(rows(&text).filter(|r| r.len() >= 3).map(|r| {
        let recent = r[2] == "true";
        let path = r[0].to_string();
        let parent = Path::new(&path).parent().map(|p| file_name(&p.to_string_lossy())).unwrap_or_default();
        Item {
            name: format!("{parent} / {}", file_name(&path)),
            group: "Build folders".into(),
            size: r[1].parse::<u64>().unwrap_or(0) * 1024,
            advice: if recent { "check" } else { "safe" },
            why: if recent { "Changed in the last week.".into() } else { "Comes back when you rebuild.".into() },
            checked: false,
            path,
        }
    }).collect())
}

fn scan_installers(app: &AppHandle) -> Out<Vec<Item>> {
    let text = adapter(app, &["installers-scan"])?;
    Ok(rows(&text).filter(|r| r.len() >= 2).map(|r| Item {
        name: file_name(r[0]),
        group: "Installer files".into(),
        size: r[1].parse().unwrap_or(0),
        advice: "check",
        why: "Fine to remove once the app is installed.".into(),
        checked: false,
        path: r[0].to_string(),
    }).collect())
}

/// Caches that are safe to clear and large things worth knowing about.
fn scan_devai(app: &AppHandle, home: &Path) -> Out<Vec<Item>> {
    const FOUND: &[(&str, &str, &str, &str)] = &[
        (".npm/_cacache", "npm download cache", "safe", "Downloads again when needed."),
        ("Library/Caches/pip", "pip download cache", "safe", "Downloads again when needed."),
        ("Library/Caches/Homebrew", "Homebrew downloads", "safe", "Downloads again when needed."),
        ("Library/Caches/Yarn", "Yarn cache", "safe", "Downloads again when needed."),
        (".cache/uv", "uv cache", "safe", "Downloads again when needed."),
        (".bun/install/cache", "Bun cache", "safe", "Downloads again when needed."),
        ("Library/Developer/Xcode/DerivedData", "Xcode build data", "check", "Xcode rebuilds it. The next build is slower."),
        (".cache/huggingface", "Hugging Face models", "check", "AI models. Downloading them again can take a long time."),
        (".ollama/models", "Ollama models", "keep", "Manage these with Ollama."),
        ("Library/Application Support/LM Studio", "LM Studio data", "keep", "Holds models and chats."),
        ("Library/Containers/com.docker.docker", "Docker data", "keep", "Holds containers and databases."),
        (".claude", "Claude Code history", "keep", "Your chat history."),
        (".codex", "Codex history", "keep", "Your chat history."),
    ];
    Ok(FOUND.iter().enumerate().filter_map(|(n, (rel, name, advice, why))| {
        tell(app, "devai", "Measuring", n, FOUND.len(), name);
        let path = home.join(rel);
        if !path.exists() {
            return None;
        }
        Some(Item {
            path: path.to_string_lossy().into_owned(),
            name: (*name).into(),
            group: "Developer and AI storage".into(),
            size: size_of(&path),
            advice,
            why: (*why).into(),
            checked: false,
        })
    }).collect())
}

fn scan_leftovers(app: &AppHandle, home: &Path, bundle: &str, name: &str, at: &str) -> Out<Vec<Item>> {
    let at_path = Path::new(at);
    if at_path.extension().is_none_or(|e| e != "app") || !at_path.is_dir() {
        return Err("That is not an app.".into());
    }
    if bundle.starts_with("com.apple.") || bundle == "io.github.reachneoagent-commits.cleanflow" {
        return Err("Cleanflow will not uninstall this app.".into());
    }
    let mut items = vec![Item {
        path: at.into(),
        name: file_name(at),
        group: "App".into(),
        size: size_of(at_path),
        advice: "safe",
        why: "The app itself.".into(),
        checked: true,
    }];
    let text = adapter(app, &["leftovers", bundle, name])?;
    let found: Vec<_> = rows(&text).collect();
    let total = found.len();
    items.extend(found.into_iter().enumerate().filter_map(|(n, r)| {
        let path = r.first()?.to_string();
        tell(app, "leftovers", "Measuring leftover files", n, total, &short(&path, home));
        Path::new(&path).symlink_metadata().ok()?;
        // Shared folders can belong to more than one app, so they start unticked.
        let shared = path.contains("/Group Containers/");
        Some(Item {
            name: file_name(&path),
            group: "Leftover files".into(),
            size: size_of(Path::new(&path)),
            advice: if shared { "check" } else { "safe" },
            why: if shared { "Shared folder. Another app may use it." } else { "Left behind by the app." }.into(),
            checked: !shared,
            path,
        })
    }));
    Ok(items)
}

#[derive(Deserialize)]
pub struct Target {
    bundle: String,
    name: String,
    path: String,
}

#[tauri::command]
pub async fn scan(app: AppHandle, kind: String, targets: Option<Vec<Target>>) -> Out<Vec<Item>> {
    let task = kind.clone();
    looking(&task, move || {
        let home = home()?;
        let never = never_of(&settings_of(&app)?, &home);
        let items = match (kind.as_str(), &targets) {
            ("clean", _) => scan_clean(&app, &home)?,
            ("purge", _) => scan_purge(&app)?,
            ("installers", _) => scan_installers(&app)?,
            ("devai", _) => scan_devai(&app, &home)?,
            ("leftovers", Some(all)) if !all.is_empty() => {
                let mut found: Vec<Item> = Vec::new();
                let mut listed = HashSet::new();
                for t in all {
                    for item in scan_leftovers(&app, &home, &t.bundle, &t.name, &t.path)? {
                        // Two apps can share a folder; it is listed once.
                        if listed.insert(item.path.clone()) {
                            found.push(Item { group: t.name.clone(), ..item });
                        }
                    }
                }
                found
            }
            _ => return Err("unknown scan".into()),
        };
        Ok(finish(&app, &app.state::<Seen>(), &kind, &home, &never, items))
    }).await
}

#[derive(Serialize, Deserialize, Clone)]
struct Moved {
    from: String,
    to: String,
    size: u64,
}

#[derive(Serialize, Deserialize)]
pub struct Entry {
    id: u64,
    label: String,
    items: Vec<Moved>,
}

#[derive(Serialize)]
pub struct Failed {
    path: String,
    reason: String,
}

#[derive(Serialize)]
pub struct Removed {
    count: usize,
    bytes: u64,
    failed: Vec<Failed>,
}

fn history_of(app: &AppHandle) -> Out<Vec<Entry>> {
    match std::fs::read_to_string(data_dir(app)?.join("history.jsonl")) {
        Ok(text) => Ok(text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Vec::new()),
        Err(e) => Err(e.to_string()),
    }
}

/// The processes running from inside an app: the app, its helpers and its extensions.
fn running_from(app_path: &str) -> Out<Vec<(i32, String)>> {
    let mut c = command("/bin/ps");
    c.args(["-Axo", "pid=,comm="]);
    let inside = format!("{app_path}/");
    Ok(output(c)?.lines().filter_map(|l| {
        let (pid, comm) = l.trim().split_once(' ')?;
        let comm = comm.trim();
        comm.starts_with(&inside).then(|| (pid.parse().ok(), comm.to_string()))
    }).filter_map(|(pid, comm)| Some((pid?, comm))).collect())
}

/// Widgets and services are started by macOS, so the person cannot quit them.
fn background(comm: &str) -> bool {
    comm.contains(".appex/") || comm.contains(".xpc/")
}

fn stop(pid: i32) {
    let mut c = command("/bin/kill");
    c.arg(pid.to_string());
    let _ = output(c);
}

/// Quits an app the normal way, so it can offer to save. False if it is still open afterwards.
fn quit(bundle: &str) -> Out<bool> {
    let mut asked = HashSet::new();
    for tick in 0..40 {
        let open: Vec<_> = running_from(bundle)?.into_iter().filter(|(_, c)| !background(c)).collect();
        if open.is_empty() {
            for (pid, _) in running_from(bundle)? {
                stop(pid);
            }
            return Ok(true);
        }
        for (pid, _) in open {
            match NSRunningApplication::runningApplicationWithProcessIdentifier(pid) {
                Some(running) if asked.insert(pid) => {
                    running.terminate();
                }
                // A plain helper program has no way to be asked, so it is stopped once the app has had time.
                None if tick >= 8 => stop(pid),
                _ => {}
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(250));
    }
    Ok(false)
}

#[tauri::command]
pub async fn remove(app: AppHandle, kind: String, paths: Vec<String>, label: String) -> Out<Removed> {
    blocking(move || {
        let home = home()?;
        let settings = settings_of(&app)?;
        let never = never_of(&settings, &home);
        let allowed = {
            let seen = app.state::<Seen>();
            let map = seen.0.lock().unwrap();
            match map.get(&kind) {
                Some((at, set)) if at.elapsed() < FRESH => set.clone(),
                _ => return Err("That scan is old. Scan again first.".into()),
            }
        };
        if kind == "leftovers" {
            let mut open = Vec::new();
            // Only an app that is really about to move is quit.
            for bundle in paths.iter().filter(|p| p.ends_with(".app")) {
                let at = Path::new(bundle);
                if !allowed.contains(at) || safety::check(at, &home, &never).is_err() {
                    continue;
                }
                let name = file_name(bundle).trim_end_matches(".app").to_string();
                tell(&app, &kind, "Quitting open apps", 0, paths.len(), &name);
                if !quit(bundle)? {
                    open.push(name);
                }
            }
            if !open.is_empty() {
                return Err(format!("{} did not quit. It may be waiting for you to save. Quit it, then try again. Nothing was removed.", open.join(", ")));
            }
        }
        let mut done = Removed { count: 0, bytes: 0, failed: Vec::new() };
        let mut moved = Vec::new();
        let id = SystemTime::now().duration_since(UNIX_EPOCH).map_err(|e| e.to_string())?.as_millis() as u64;
        let total = paths.len();
        for (n, path) in paths.into_iter().enumerate() {
            tell(&app, &kind, "Moving to the Trash", n, total, &short(&path, &home));
            let at = PathBuf::from(&path);
            let verdict = if allowed.contains(&at) { safety::check(&at, &home, &never) } else { Err("not in the last scan".into()) };
            if let Err(reason) = verdict {
                done.failed.push(Failed { path, reason });
                continue;
            }
            let size = size_of(&at);
            match safety::trash(&at) {
                Ok(to) => moved.push(Moved { from: path.clone(), to: to.to_string_lossy().into_owned(), size }),
                Err(reason) => {
                    done.failed.push(Failed { path, reason });
                    continue;
                }
            }
            done.count += 1;
            done.bytes += size;
        }
        if !moved.is_empty() {
            let line = serde_json::to_string(&Entry { id, label, items: moved }).map_err(|e| e.to_string())?;
            let mut file = std::fs::OpenOptions::new().create(true).append(true).open(data_dir(&app)?.join("history.jsonl")).map_err(|e| e.to_string())?;
            writeln!(file, "{line}").map_err(|e| e.to_string())?;
        }
        Ok(done)
    }).await
}

#[tauri::command]
pub fn history(app: AppHandle) -> Out<Vec<Entry>> {
    let mut all = history_of(&app)?;
    all.reverse();
    Ok(all)
}

/// Moves one history entry's items back where they were, without overwriting anything.
#[tauri::command]
pub async fn put_back(app: AppHandle, id: u64) -> Out<String> {
    blocking(move || {
        let entry = history_of(&app)?.into_iter().find(|e| e.id == id).ok_or("No such entry.")?;
        let (mut back, mut kept) = (0, 0);
        let total = entry.items.len();
        for (n, item) in entry.items.into_iter().enumerate() {
            tell(&app, "history", "Putting back", n, total, &item.from);
            let (from, to) = (Path::new(&item.from), Path::new(&item.to));
            if from.symlink_metadata().is_ok() || to.symlink_metadata().is_err() {
                kept += 1;
                continue;
            }
            if let Some(parent) = from.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            match std::fs::rename(to, from) {
                Ok(()) => back += 1,
                Err(_) => kept += 1,
            }
        }
        Ok(if kept == 0 {
            format!("Put back {back} items.")
        } else {
            format!("Put back {back}. {kept} could not be moved: check the Trash in Finder.")
        })
    }).await
}

#[tauri::command]
pub fn reveal(path: String) -> Out<()> {
    if !Path::new(&path).is_absolute() || !Path::new(&path).exists() {
        return Err("That file is no longer there.".into());
    }
    let mut c = command("/usr/bin/open");
    c.args(["-R", &path]);
    output(c).map(drop)
}

#[tauri::command]
pub fn open_trash() -> Out<()> {
    // Opening ~/.Trash by its path shows the home folder, so Finder is asked for its Trash.
    let mut c = command("/usr/bin/osascript");
    c.args(["-e", "tell application \"Finder\" to open trash", "-e", "tell application \"Finder\" to activate"]);
    output(c).map(drop).map_err(|_| "Cleanflow could not open the Trash. Allow it under System Settings, Privacy & Security, Automation, or open it from the Dock.".into())
}

#[tauri::command]
pub async fn apps(app: AppHandle) -> Out<String> {
    looking("apps", move || {
        let mut c = command("/bin/bash");
        let root = engine(&app)?;
        let script = [root.join("bin/uninstall.sh"), root.join("../../bin/uninstall.sh")];
        let script = script.iter().find(|p| p.is_file()).ok_or("The engine is missing.")?;
        c.arg(script).arg("--list");
        output(c)
    }).await
}

#[tauri::command]
pub async fn updates() -> Out<String> {
    looking("updates", || {
        let mut c = command("/usr/bin/env");
        c.args(["brew", "outdated", "--cask", "--json=v2"]);
        output(c).map_err(|_| "Updates need Homebrew, and it did not answer.".into())
    }).await
}

#[tauri::command]
pub async fn update_app(app: AppHandle, cask: String) -> Out<()> {
    if cask.is_empty() || cask.starts_with('-') || !cask.chars().all(|c| c.is_ascii_alphanumeric() || "-@.+_".contains(c)) {
        return Err("Unknown app.".into());
    }
    blocking(move || {
        let mut c = command("/usr/bin/env");
        c.args(["brew", "upgrade", "--cask", &cask]);
        stream(c, |raw| {
            let text = plain(raw);
            if !text.is_empty() {
                tell(&app, "update", &cask, 0, 0, &text);
            }
        }).map(drop)
    }).await
}

#[derive(Serialize)]
pub struct Agent {
    label: String,
    on: bool,
}

fn gui_domain() -> Out<String> {
    let mut c = command("/usr/bin/id");
    c.arg("-u");
    Ok(format!("gui/{}", output(c)?.trim()))
}

fn agent_labels() -> Out<Vec<String>> {
    let Ok(entries) = std::fs::read_dir(home()?.join("Library/LaunchAgents")) else { return Ok(Vec::new()) };
    let mut labels: Vec<String> = entries.flatten()
        .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".plist").map(str::to_string))
        .filter(|l| !l.starts_with("com.apple."))
        .collect();
    labels.sort();
    Ok(labels)
}

#[tauri::command]
pub async fn startup() -> Out<Vec<Agent>> {
    blocking(|| {
        let mut c = command("/bin/launchctl");
        c.args(["print-disabled", &gui_domain()?]);
        let off = output(c)?;
        Ok(agent_labels()?.into_iter().map(|label| {
            let on = !off.contains(&format!("\"{label}\" => disabled")) && !off.contains(&format!("\"{label}\" => true"));
            Agent { label, on }
        }).collect())
    }).await
}

/// Turns a login helper off or on. The file stays, so this can always be undone.
#[tauri::command]
pub async fn set_startup(label: String, on: bool) -> Out<()> {
    blocking(move || {
        if !agent_labels()?.contains(&label) {
            return Err("Unknown login item.".into());
        }
        let mut c = command("/bin/launchctl");
        c.arg(if on { "enable" } else { "disable" }).arg(format!("{}/{label}", gui_domain()?));
        output(c).map(drop)
    }).await
}

#[tauri::command]
pub async fn optimize_list(app: AppHandle) -> Out<Vec<(String, String, String)>> {
    blocking(move || {
        let text = adapter(&app, &["optimize-list"])?;
        Ok(rows(&text).filter(|r| r.len() >= 3).map(|r| (r[0].into(), r[1].into(), r[2].into())).collect())
    }).await
}

#[tauri::command]
pub async fn optimize_run(app: AppHandle, action: String) -> Out<String> {
    blocking(move || {
        let list = adapter(&app, &["optimize-list"])?;
        if !rows(&list).any(|r| r.first() == Some(&action.as_str())) {
            return Err("Unknown task.".into());
        }
        adapter(&app, &["optimize-run", &action, "run"])
    }).await
}

#[tauri::command]
pub async fn slim_scan(app: AppHandle) -> Out<Vec<Item>> {
    looking("slim", move || {
        let text = adapter(&app, &["slim-scan"])?;
        let items: Vec<Item> = rows(&text).filter(|r| r.len() >= 2).map(|r| Item {
            name: file_name(r[0]).trim_end_matches(".app").into(),
            group: "Apps with Intel code".into(),
            size: r[1].parse().unwrap_or(0),
            advice: "check",
            why: "The original goes to the Trash.".into(),
            checked: false,
            path: r[0].into(),
        }).collect();
        if jobs::stopped() {
            return Ok(Vec::new());
        }
        let set = items.iter().map(|i| PathBuf::from(&i.path)).collect();
        app.state::<Seen>().0.lock().unwrap().insert("slim".into(), (Instant::now(), set));
        Ok(items)
    }).await
}

#[tauri::command]
pub async fn slim_run(app: AppHandle, paths: Vec<String>) -> Out<String> {
    blocking(move || {
        let ok = app.state::<Seen>().0.lock().unwrap().get("slim")
            .is_some_and(|(at, set)| at.elapsed() < FRESH && paths.iter().all(|p| set.contains(Path::new(p))));
        if !ok {
            return Err("Scan again first.".into());
        }
        let mut args = vec!["slim-run"];
        args.extend(paths.iter().map(String::as_str));
        let mut c = command("/bin/bash");
        c.arg(engine(&app)?.join("adapter.sh")).args(&args);
        let (mut n, total) = (0, paths.len());
        tell(&app, "slim", "Slimming", n, total, "");
        let text = stream(c, |raw| {
            let text = plain(raw);
            if let Some(row) = text.strip_prefix("CF\t") {
                n += 1;
                tell(&app, "slim", "Slimming", n, total, row.split('\t').nth(1).unwrap_or(""));
            } else if !text.is_empty() {
                tell(&app, "slim", "Slimming", n, total, &text);
            }
        })?;
        let done = rows(&text).filter(|r| r.first() == Some(&"ok")).count();
        let failed: Vec<String> = rows(&text).filter(|r| r.first() == Some(&"failed") && r.len() >= 3)
            .map(|r| format!("{}: {}", file_name(r[1]), r[2])).collect();
        Ok(format!("Slimmed {done}. {}", failed.join("; ")))
    }).await
}

#[tauri::command]
pub async fn analyze(app: AppHandle, path: Option<String>) -> Out<String> {
    looking("analyze", move || {
        let home = home()?;
        let at = path.map(PathBuf::from).unwrap_or_else(|| home.clone());
        if !at.is_absolute() || !at.is_dir() {
            return Err("That folder is not there.".into());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut c = command(&exe.with_file_name("cleanflow-analyze").to_string_lossy());
        c.arg("--json").arg(&at);
        let text = output(c)?;
        // Anything listed here may be chosen for the Trash, subject to the same checks.
        let listed: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let set = listed["entries"].as_array().into_iter().flatten()
            .filter_map(|e| e["path"].as_str().map(PathBuf::from)).collect();
        if jobs::stopped() {
            return Ok(text);
        }
        app.state::<Seen>().0.lock().unwrap().insert("analyze".into(), (Instant::now(), set));
        Ok(text)
    }).await
}

#[derive(Serialize)]
pub struct Machine {
    servers: Vec<(String, String, String)>,
    tools: Vec<(String, String)>,
    repos: Vec<(String, String)>,
}

fn find_repos(dir: &Path, depth: u8, found: &mut Vec<PathBuf>) {
    if found.len() >= 40 || jobs::stopped() {
        return;
    }
    if dir.join(".git").is_dir() {
        found.push(dir.to_path_buf());
        return;
    }
    if depth == 0 {
        return;
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        if e.file_type().is_ok_and(|t| t.is_dir()) && !e.file_name().to_string_lossy().starts_with('.') {
            find_repos(&e.path(), depth - 1, found);
        }
    }
}

/// What is installed, listening and checked out. Looks only.
#[tauri::command]
pub async fn machine() -> Out<Machine> {
    looking("machine", || {
        let home = home()?;
        let mut c = command("/usr/sbin/lsof");
        c.args(["-nP", "-iTCP", "-sTCP:LISTEN", "-Fpcn"]);
        let (mut pid, mut name, mut servers) = (String::new(), String::new(), Vec::new());
        let mut had = HashSet::new();
        for line in output(c).unwrap_or_default().lines() {
            match line.split_at(line.len().min(1)) {
                ("p", v) => pid = v.into(),
                ("c", v) => name = v.into(),
                ("n", v) => {
                    let port = v.rsplit(':').next().unwrap_or(v).to_string();
                    if had.insert((pid.clone(), port.clone())) {
                        servers.push((name.clone(), port, pid.clone()));
                    }
                }
                _ => {}
            }
        }
        let tools = ["git", "node", "npm", "python3", "uv", "cargo", "go", "brew", "docker", "ollama", "claude", "codex"]
            .iter().filter_map(|t| {
                let mut c = command("/usr/bin/which");
                c.arg(t);
                output(c).ok().map(|p| (t.to_string(), p.trim().to_string()))
            }).collect();
        let mut dirs = Vec::new();
        for root in ["Projects", "projects", "GitHub", "dev", "code", "Developer"] {
            find_repos(&home.join(root), 3, &mut dirs);
        }
        dirs.dedup_by_key(|d| d.canonicalize().ok());
        let repos = dirs.into_iter().map(|d| {
            let mut c = command("/usr/bin/env");
            // Status only: no locks, no hooks, no background monitor.
            c.args(["git", "--no-optional-locks", "-c", "core.fsmonitor=false", "-C"]).arg(&d).args(["status", "--porcelain", "-b"]);
            let state = match output(c) {
                Ok(text) if text.lines().count() > 1 => "has changes not committed",
                Ok(text) if text.contains("ahead") => "has work not pushed",
                Ok(_) => "clean",
                Err(_) => "could not read",
            };
            (d.to_string_lossy().into_owned(), state.to_string())
        }).collect();
        Ok(Machine { servers, tools, repos })
    }).await
}

/// Asks an app to quit the normal way, so it can offer to save first.
#[tauri::command]
pub async fn quit_app(name: String) -> Out<()> {
    blocking(move || {
        let bundle = [PathBuf::from("/Applications"), home()?.join("Applications")].iter()
            .map(|d| d.join(format!("{name}.app"))).find(|p| p.is_dir())
            .ok_or("Only apps in your Applications folder can be quit from here.")?;
        if name == "Cleanflow" || name.contains('/') || name.contains('"') || name.contains('\\') {
            return Err("Cleanflow will not quit that.".into());
        }
        let mut c = command("/usr/bin/osascript");
        c.args(["-e", "on run argv", "-e", "tell application (item 1 of argv) to quit", "-e", "end run", "--"]).arg(bundle);
        output(c).map(drop)
    }).await
}

#[cfg(test)]
mod tests {
    #[test]
    fn lines_arrive_as_they_are_printed() {
        let mut c = std::process::Command::new("/bin/sh");
        c.args(["-c", "printf '\\033[1;35m> One\\033[0m\\nrow\\nlast'"]);
        let mut seen = Vec::new();
        let all = super::stream(c, |l| seen.push(super::plain(l))).unwrap();
        assert_eq!(seen, ["> One", "row", "last"]);
        assert!(all.ends_with("row\nlast"));
    }

    #[test]
    fn reads_the_preview_list() {
        let found = super::parse_clean_list("# notes\n\n=== Browsers ===\n/a/b  # 1.5MB\n/c # d  # size unknown\nnot a path\n");
        assert_eq!(found, vec![("/a/b".into(), "Browsers".into(), 1_500_000), ("/c # d".into(), "Browsers".into(), 0)]);
    }
}
