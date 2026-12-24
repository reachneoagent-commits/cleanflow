//! Every screen's commands. Scans only look; `remove` and `put_back` are the file changes.

use base64::Engine;
use objc2_app_kit::NSRunningApplication;
use objc2_foundation::NSString;
use std::collections::{HashMap, HashSet};
use std::io::{BufRead, BufReader, Read, Write};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::Mutex;
use std::time::{Duration, Instant, SystemTime, UNIX_EPOCH};

use serde::{Deserialize, Serialize};
use tauri::{AppHandle, Emitter, Manager};

use crate::{forgotten, jobs, safety, startup, trace};

type Out<T> = Result<T, String>;

/// Paths the last scans showed. Nothing outside these lists can be removed.
#[derive(Default)]
pub struct Seen(Mutex<HashMap<String, (Instant, HashSet<PathBuf>)>>);

/// Which files the last look found to be the same inside, so one of them always stays.
#[derive(Default)]
pub struct Twins(Mutex<Vec<Vec<forgotten::Copy>>>);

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

pub(crate) fn short(path: &str, home: &Path) -> String {
    match Path::new(path).strip_prefix(home) {
        Ok(rest) => format!("~/{}", rest.display()),
        Err(_) => path.to_string(),
    }
}

/// Size on disk of a file or folder, without following links.
pub(crate) fn size_of(path: &Path) -> u64 {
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

fn advice(path: &str, home: &Path) -> (&'static str, &'static str) {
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
        None if safety::disposable(Path::new(path), home) => ("safe", "Cache or log. It is rebuilt when needed."),
        None => ("check", "Not a place Cleanflow knows as a cache. Read the path first."),
    }
}

/// The app a cache folder belongs to, from a folder named with the app's own id.
fn owner(path: &str) -> Option<&str> {
    let (_, rest) = path.split_once("/Library/Caches/").or_else(|| path.split_once("/Library/Containers/"))?;
    let id = rest.split('/').next()?;
    (id.split('.').count() > 2).then_some(id)
}

/// The name of an app that is open now, by its id.
fn open_app(id: &str) -> Option<String> {
    let running = NSRunningApplication::runningApplicationsWithBundleIdentifier(&NSString::from_str(id));
    let first = running.firstObject()?;
    Some(first.localizedName().map_or_else(|| id.to_string(), |n| n.to_string()))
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
        let at = Path::new(&item.path);
        let verdict = if kind == "leftovers" { safety::check_traced(at, home, never) } else { safety::check(at, home, never) };
        if item.group == trace::MENTIONS {
            continue;
        }
        if kind == "leftovers" && verdict.is_ok() {
            let unsaved = safety::unsaved_within(at);
            if !unsaved.is_empty() {
                let names: Vec<String> = unsaved.iter().take(3).map(|r| r.strip_prefix(at).map_or_else(|_| String::new(), |p| p.display().to_string())).filter(|n| !n.is_empty()).collect();
                let more = if unsaved.len() > 3 { " and others" } else { "" };
                item.advice = "check";
                item.checked = false;
                item.why = format!("{} Project copies inside have changes: {}{more}.", item.why, if names.is_empty() { "this folder".into() } else { names.join(", ") });
            }
        }
        if let Err(why) = verdict {
            item.advice = "keep";
            item.why = format!("Cleanflow will not remove it: {why}.");
            item.checked = false;
        }
    }
    // What Cleanflow will not remove is not shown. An uninstall still gets the count, so nobody thinks everything went.
    if kind != "leftovers" {
        items.retain(|i| i.advice != "keep");
    }
    items.sort_by(|a, b| b.size.cmp(&a.size));
    let allowed = items.iter().filter(|i| i.advice != "keep").map(|i| PathBuf::from(&i.path)).collect();
    if !jobs::stopped() {
        seen.0.lock().unwrap().insert(kind.to_string(), (Instant::now(), allowed));
    }
    items
}

/// Cache folders the engine does not know by name. They are shown, and never ticked for the person.
/// Apple's own are left out: the engine lists the ones that are fine to clear.
fn other_caches(home: &Path, known: &[String]) -> Vec<(String, u64)> {
    const WORTH: u64 = 5_000_000;
    let Ok(entries) = std::fs::read_dir(home.join("Library/Caches")) else { return Vec::new() };
    entries.flatten().filter(|e| e.file_type().is_ok_and(|t| t.is_dir())).filter_map(|e| {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let path = e.path().to_string_lossy().into_owned();
        let inside = format!("{path}/");
        let apple = name.contains("com.apple.") || !name.contains('.') && ["cloudkit", "familycircle", "geoservices", "passkit", "askpermissiond"].contains(&name.as_str());
        if apple || known.iter().any(|k| *k == path || k.starts_with(&inside)) {
            return None;
        }
        let size = size_of(&e.path());
        (size >= WORTH).then_some((path, size))
    }).collect()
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
    // An open app may be writing to its cache, so that one waits until the app is closed.
    let mut open: HashMap<String, Option<String>> = HashMap::new();
    let listed = parse_clean_list(&text);
    let known: Vec<String> = listed.iter().map(|(p, ..)| p.clone()).collect();
    let extra: Vec<Item> = other_caches(home, &known).into_iter().map(|(path, size)| {
        let why = match owner(&path).and_then(open_app) {
            Some(name) => format!("{name} is open and may be using it. Quit it first."),
            None => "An app's cache. The app makes it again, but may be slower the first time.".into(),
        };
        Item { name: file_name(&path), group: "App caches".into(), size, advice: "check", why, checked: false, path }
    }).collect();
    Ok(listed.into_iter().filter(|(p, ..)| Path::new(p).symlink_metadata().is_ok()).map(|(path, group, size)| {
        let (advice, why) = advice(&path, home);
        let user = owner(&path).and_then(|id| open.entry(id.into()).or_insert_with(|| open_app(id)).clone());
        let (advice, why) = match user {
            Some(name) if advice == "safe" => ("check", format!("{name} is open and may be using it. Quit it first.")),
            _ => (advice, why.to_string()),
        };
        Item { name: file_name(&path), group, size, advice, why, checked: advice == "safe", path }
    }).chain(extra).collect())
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
        ("Library/Caches/ms-playwright", "Playwright test browsers", "safe", "Downloads again when needed."),
        ("Library/Caches/go-build", "Go build cache", "safe", "Rebuilt on the next build."),
        ("Library/Caches/node-gyp", "Node build files", "safe", "Downloads again when needed."),
        ("Library/Caches/pnpm", "pnpm cache", "safe", "Downloads again when needed."),
        (".npm/_npx", "npx tools", "safe", "Downloads again when needed."),
        ("Library/pnpm/store", "pnpm package store", "check", "Projects share it. pnpm downloads it again."),
        (".cargo/registry", "Rust libraries", "check", "Downloaded again on the next build."),
        (".cargo/git", "Rust libraries from Git", "check", "Downloaded again on the next build."),
        (".gradle/caches", "Gradle cache", "check", "Downloaded again on the next build."),
        ("Library/Application Support/Google/Chrome/OptGuideOnDeviceModel", "Chrome's built-in AI model", "check", "Chrome may download it again. Quit Chrome first."),
        (".lmstudio/models", "LM Studio models", "check", "AI models. Downloading them again can take a long time."),
        (".omlx/models", "oMLX models", "check", "AI models. Downloading them again can take a long time."),
        (".cache/puppeteer", "Puppeteer test browsers", "safe", "Downloads again when needed."),
        (".hermes/cache/uv", "Hermes uv cache", "safe", "Downloads again when needed."),
        (".hermes/cache/pnpm", "Hermes pnpm cache", "safe", "Downloads again when needed."),
        (".omlx/cache", "oMLX cache", "safe", "Rebuilt when needed."),
    ];
    let mut items: Vec<Item> = FOUND.iter().enumerate().filter_map(|(n, (rel, name, advice, why))| {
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
    }).filter(|i| i.size > 0).collect();
    for i in &mut items {
        i.group = if i.why.contains("AI model") || i.name.contains("AI model") || i.name.ends_with("models") { "AI models" }
            else { "Developer caches" }.into();
    }
    items.extend(old_backups(&home.join(".hermes")));
    items.extend(hugging_face(app, &home.join(".cache/huggingface/hub")));
    Ok(items)
}

/// Whole copies of its database that Hermes makes before an update and never clears.
fn old_backups(dir: &Path) -> Vec<Item> {
    std::fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| {
        let name = e.file_name().to_string_lossy().into_owned();
        (name.starts_with("state.db.pre-update") && name.ends_with(".bak")).then(|| Item {
            size: size_of(&e.path()), path: e.path().to_string_lossy().into_owned(), name, group: "Old backups".into(),
            advice: "check", why: "A copy Hermes made before an update. The database it uses now is a separate file.".into(), checked: false,
        })
    }).collect()
}

/// Each downloaded model on its own row, and downloads that never finished.
fn hugging_face(app: &AppHandle, hub: &Path) -> Vec<Item> {
    let Ok(entries) = std::fs::read_dir(hub) else { return Vec::new() };
    let mut items = Vec::new();
    for e in entries.flatten() {
        let folder = e.file_name().to_string_lossy().into_owned();
        let Some((kind, name)) = folder.split_once("--") else { continue };
        let name = name.replace("--", "/");
        tell(app, "devai", "Measuring", 0, 0, &name);
        let row = |path: PathBuf, name: String, advice, why: &str| Item {
            size: size_of(&path), path: path.to_string_lossy().into_owned(), name, group: "AI models".into(), advice, why: why.into(), checked: false,
        };
        let mut partial = Vec::new();
        for b in std::fs::read_dir(e.path().join("blobs")).into_iter().flatten().flatten() {
            // A download still running keeps changing its file.
            let still = b.metadata().and_then(|m| m.modified()).is_ok_and(|t| t.elapsed().is_ok_and(|d| d > Duration::from_secs(24 * 3600)));
            if still && b.file_name().to_string_lossy().ends_with(".incomplete") {
                partial.push(row(b.path(), format!("{name} (unfinished download)"), "safe", "A download that stopped partway. Nothing uses it."));
            }
        }
        let mut whole = row(e.path(), name, "check", if kind == "models" { "An AI model from Hugging Face. Downloading it again can take a long time." } else { "A Hugging Face download. It can be downloaded again." });
        whole.size -= partial.iter().map(|p| p.size).sum::<u64>().min(whole.size);
        items.push(whole);
        items.extend(partial);
    }
    items
}

/// Spotlight's list of apps, wherever they are kept. Empty when Spotlight is off.
fn spotlight_apps() -> String {
    let mut c = command("/usr/bin/mdfind");
    c.arg("kMDItemContentType == 'com.apple.application-bundle'");
    output(c).unwrap_or_default()
}

fn known_apps(app: &AppHandle) -> Vec<trace::App> {
    data_dir(app).ok().and_then(|d| std::fs::read_to_string(d.join("known-apps.json")).ok())
        .and_then(|t| serde_json::from_str(&t).ok()).unwrap_or_default()
}

/// Remembers the apps that are here, so one dragged to the Trash later can still be traced.
fn remember(app: &AppHandle, here: &[trace::App]) {
    let mut all: HashMap<String, trace::App> = known_apps(app).into_iter().map(|a| (a.path.clone(), a)).collect();
    all.extend(here.iter().filter(|a| !a.path.starts_with("/System/") && !a.bundle.starts_with("com.apple.")).map(|a| (a.path.clone(), a.clone())));
    let list: Vec<_> = all.into_values().collect();
    if let (Ok(dir), Ok(text)) = (data_dir(app), serde_json::to_string(&list)) {
        let _ = std::fs::write(dir.join("known-apps.json"), text);
    }
}

#[derive(Serialize)]
pub struct Gone {
    name: String,
    bundle: String,
    size: u64,
    places: usize,
    /// Seconds since 1970.
    changed: u64,
}

/// Apps that are no longer here but left files behind.
#[tauri::command]
pub async fn removed_apps(app: AppHandle) -> Out<Vec<Gone>> {
    looking("removed", move || {
        let home = home()?;
        tell(&app, "removed", "Listing the apps you have", 0, 0, "");
        let here = trace::installed(&home, &spotlight_apps());
        let gone = trace::removed(&home, &here, &known_apps(&app), trace::commands(&home));
        remember(&app, &here);
        let total = gone.len();
        let mut list = Vec::new();
        for (n, old) in gone.into_iter().enumerate() {
            if jobs::stopped() {
                break;
            }
            tell(&app, "removed", "Measuring what they left", n, total, &old.name);
            let paths: Vec<PathBuf> = trace::trace(&old, &home).into_iter().filter(|f| f.place != trace::MENTIONS).map(|f| f.path).collect();
            if !paths.is_empty() {
                list.push(Gone { size: paths.iter().map(|p| size_of(p)).sum(), places: paths.len(), changed: trace::last_changed(&paths), name: old.name, bundle: old.bundle });
            }
        }
        list.sort_by(|a, b| b.size.cmp(&a.size));
        Ok(list)
    }).await
}

/// Files traced to an app, as rows. `gone` apps are a guess, so nothing starts ticked unless the
/// person picked the app for removal (`tick`), and then only what carries its own name or ID.
fn traced(app: &AppHandle, home: &Path, who: &trace::App, gone: bool, tick: bool) -> Vec<Item> {
    let found = trace::trace(who, home);
    let total = found.len();
    found.into_iter().enumerate().map(|(n, f)| {
        let path = f.path.to_string_lossy().into_owned();
        tell(app, "leftovers", "Measuring what it left", n, total, &short(&path, home));
        let sure = f.sure && !gone;
        Item {
            name: file_name(&path),
            group: f.place.into(),
            size: if f.place == trace::MENTIONS { 0 } else { size_of(&f.path) },
            advice: if f.place == trace::MENTIONS { "keep" } else if sure || (f.sure && f.place == trace::CACHES) { "safe" } else { "check" },
            why: f.why,
            checked: f.sure && (!gone || tick),
            path,
        }
    }).collect()
}

fn scan_gone(app: &AppHandle, home: &Path, bundle: &str, name: &str, tick: bool) -> Out<Vec<Item>> {
    if !trace::telling(name) && bundle.is_empty() {
        return Err("That name is too short or too common to search for safely.".into());
    }
    let here = trace::installed(home, &spotlight_apps());
    if let Some(app) = trace::still_here(name, &here) {
        return Err(format!("{app} is still installed. Uninstall it from the Installed tab."));
    }
    let known = known_apps(app).into_iter().find(|a| if bundle.is_empty() { trace::plain(&a.name) == trace::plain(name) } else { a.bundle == bundle });
    let who = trace::App { path: String::new(), ..known.unwrap_or(trace::App { name: name.into(), bundle: bundle.into(), ..Default::default() }) };
    Ok(traced(app, home, &who, true, tick))
}

fn scan_leftovers(app: &AppHandle, home: &Path, bundle: &str, name: &str, at: &str, tick: bool) -> Out<Vec<Item>> {
    if at.is_empty() {
        return scan_gone(app, home, bundle, name, tick);
    }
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
            group: place_of(&path).into(),
            size: size_of(Path::new(&path)),
            advice: if shared { "check" } else { "safe" },
            why: if shared { "Shared folder. Another app may use it." } else { "Left behind by the app." }.into(),
            checked: !shared,
            path,
        })
    }));
    // The engine knows many special cases; the tracer adds what lies outside its folders.
    let who = trace::App::read(at_path).unwrap_or_else(|| trace::App { name: name.into(), bundle: bundle.into(), path: at.into(), ..Default::default() });
    let had: Vec<PathBuf> = items.iter().map(|i| PathBuf::from(&i.path)).collect();
    items.extend(traced(app, home, &who, false, tick).into_iter().filter(|i| !had.iter().any(|h| Path::new(&i.path).starts_with(h) || h.starts_with(&i.path))));
    Ok(items)
}

/// Which kind of place a file the engine found is in.
fn place_of(path: &str) -> &'static str {
    let any = |keys: &[&str]| keys.iter().any(|k| path.contains(k));
    if any(&["/LaunchAgents/", "/LaunchDaemons/", "/PrivilegedHelperTools/"]) { trace::HELPERS }
    else if any(&["/Caches/", "/.cache/", "/Logs/", "/var/folders/"]) { trace::CACHES }
    else if any(&["/Preferences/", "/Saved Application State/", "/.config/"]) { trace::SETTINGS }
    else { trace::DATA }
}

#[derive(Deserialize)]
pub struct Target {
    bundle: String,
    name: String,
    path: String,
}

#[tauri::command]
pub async fn scan(app: AppHandle, kind: String, targets: Option<Vec<Target>>, tick: Option<bool>) -> Out<Vec<Item>> {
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
                    for item in scan_leftovers(&app, &home, &t.bundle, &t.name, &t.path, tick.unwrap_or(false))? {
                        // Two apps can share a folder; it is listed once.
                        if listed.insert(item.path.clone()) {
                            // One app is grouped by place, several by app.
                            let group = if all.len() == 1 || item.group == trace::MENTIONS { item.group.clone() } else { t.name.clone() };
                            found.push(Item { group, ..item });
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

/// The person's own files they may not need. Nothing is ever ticked for them.
#[tauri::command]
pub async fn forgotten(app: AppHandle) -> Out<forgotten::Shown> {
    looking("forgotten", move || {
        let home = home()?;
        let never = never_of(&settings_of(&app)?, &home);
        tell(&app, "forgotten", "Looking for installers", 0, 0, "");
        let installers = scan_installers(&app)?.into_iter().map(|i| PathBuf::from(i.path)).collect();
        // Files go by faster than anyone can read, so the screen hears of a few each second.
        let told = std::cell::Cell::new(None::<Instant>);
        let (shown, copies) = forgotten::find(&home, &never, installers, &|step, at| {
            if told.get().is_none_or(|t| t.elapsed() > Duration::from_millis(150)) {
                tell(&app, "forgotten", step, 0, 0, &short(at, &home));
                told.set(Some(Instant::now()));
            }
        });
        if !jobs::stopped() {
            *app.state::<Twins>().0.lock().unwrap() = copies;
            app.state::<Seen>().0.lock().unwrap().insert("forgotten".into(), (Instant::now(), shown.paths()));
        }
        Ok(shown)
    }).await
}

#[derive(Serialize, Deserialize, Clone)]
struct Moved {
    from: String,
    to: String,
    size: u64,
    /// The file's own number, so a later file with the same name in the Trash is never taken for it.
    #[serde(default)]
    ino: Option<u64>,
}

impl Moved {
    /// Whether the thing in the Trash under this name is still the one that was moved.
    fn there(&self) -> bool {
        use std::os::unix::fs::MetadataExt;
        Path::new(&self.to).symlink_metadata().is_ok_and(|m| self.ino.is_none_or(|n| n == m.ino()))
    }
}

#[derive(Serialize, Deserialize)]
pub struct Entry {
    id: u64,
    label: String,
    /// The screen it was removed from. Older entries do not have it.
    #[serde(default)]
    kind: String,
    items: Vec<Moved>,
}

/// A line in the history file that says what was put back. Older versions skip it.
#[derive(Serialize, Deserialize)]
struct Returned {
    returned: Vec<(String, Option<u64>)>,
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

/// Everything that was put back, by where it had been in the Trash and its number.
fn returned_of(app: &AppHandle) -> HashSet<(String, Option<u64>)> {
    data_dir(app).ok().and_then(|d| std::fs::read_to_string(d.join("history.jsonl")).ok()).unwrap_or_default()
        .lines().filter_map(|l| serde_json::from_str::<Returned>(l).ok()).flat_map(|r| r.returned).collect()
}

fn write_down(app: &AppHandle, line: &impl Serialize) -> Out<()> {
    let line = serde_json::to_string(line).map_err(|e| e.to_string())?;
    let mut file = std::fs::OpenOptions::new().create(true).append(true).open(data_dir(app)?.join("history.jsonl")).map_err(|e| e.to_string())?;
    writeln!(file, "{line}").map_err(|e| e.to_string())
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
        // Something inside a folder that is also going leaves with it.
        let all: HashSet<PathBuf> = paths.iter().map(PathBuf::from).collect();
        let paths: Vec<String> = paths.into_iter().filter(|p| !Path::new(p).ancestors().skip(1).any(|a| all.contains(a))).collect();
        let total = paths.len();
        let last = if kind == "forgotten" { forgotten::last_copies(&app.state::<Twins>().0.lock().unwrap(), &all) } else { HashSet::new() };
        for (n, path) in paths.into_iter().enumerate() {
            tell(&app, &kind, "Moving to the Trash", n, total, &short(&path, &home));
            let at = PathBuf::from(&path);
            let rule = if kind == "leftovers" { safety::check_traced }
                else if kind == "forgotten" && at.parent() == Some(home.join(safety::BACKUPS).as_path()) { safety::check_backup }
                else { safety::check };
            let verdict = if last.contains(&at) { Err("it is the last copy. Look again first".into()) } else if allowed.contains(&at) { rule(&at, &home, &never) } else { Err("not in the last scan".into()) };
            if let Err(reason) = verdict {
                done.failed.push(Failed { path, reason });
                continue;
            }
            let size = size_of(&at);
            match safety::trash(&at) {
                Ok(to) => {
                    use std::os::unix::fs::MetadataExt;
                    let ino = to.symlink_metadata().ok().map(|m| m.ino());
                    moved.push(Moved { from: path.clone(), to: to.to_string_lossy().into_owned(), size, ino });
                }
                Err(reason) => {
                    done.failed.push(Failed { path, reason });
                    continue;
                }
            }
            done.count += 1;
            done.bytes += size;
        }
        if !moved.is_empty() {
            write_down(&app, &Entry { id, label, kind, items: moved })?;
        }
        Ok(done)
    }).await
}

#[derive(Serialize)]
pub struct Shown {
    #[serde(flatten)]
    entry: Entry,
    /// How many of its items are still in the Trash.
    left: usize,
    /// Bytes still in the Trash, and bytes that left it for good.
    waiting: u64,
    freed: u64,
}

/// What became of one thing: still in the Trash, back where it was, or gone for good.
fn fate(item: &Moved, returned: &HashSet<(String, Option<u64>)>) -> (u64, u64) {
    use std::os::unix::fs::MetadataExt;
    let home_again = || item.ino.is_some() && Path::new(&item.from).symlink_metadata().is_ok_and(|m| Some(m.ino()) == item.ino);
    if item.there() { (item.size, 0) }
    else if returned.contains(&(item.to.clone(), item.ino)) || home_again() { (0, 0) }
    else { (0, item.size) }
}

#[tauri::command]
pub async fn history(app: AppHandle) -> Out<Vec<Shown>> {
    blocking(move || {
        let returned = returned_of(&app);
        let mut all: Vec<Shown> = history_of(&app)?.into_iter().map(|entry| {
            let (waiting, freed) = entry.items.iter().map(|i| fate(i, &returned)).fold((0, 0), |a, b| (a.0 + b.0, a.1 + b.1));
            Shown { left: entry.items.iter().filter(|i| i.there()).count(), waiting, freed, entry }
        }).collect();
        all.reverse();
        Ok(all)
    }).await
}

/// Moves items back where they were, without overwriting anything. Returns how many, in words.
fn back(app: &AppHandle, items: Vec<Moved>) -> String {
    let (mut back, mut kept) = (0, 0);
    let mut returned = Vec::new();
    let total = items.len();
    for (n, item) in items.into_iter().enumerate() {
        tell(app, "history", "Putting back", n, total, &item.from);
        let from = Path::new(&item.from);
        if from.symlink_metadata().is_ok() || !item.there() {
            kept += 1;
            continue;
        }
        if let Some(parent) = from.parent() {
            let _ = std::fs::create_dir_all(parent);
        }
        match std::fs::rename(&item.to, from) {
            Ok(()) => {
                back += 1;
                returned.push((item.to, item.ino));
            }
            Err(_) => kept += 1,
        }
    }
    if !returned.is_empty() {
        let _ = write_down(app, &Returned { returned });
    }
    let things = if back == 1 { "item" } else { "items" };
    if kept == 0 {
        format!("Put back {back} {things}.")
    } else {
        format!("Put back {back} {things}. {kept} could not be moved: something is already there, or it has left the Trash.")
    }
}

/// Puts back everything these history entries moved that is still in the Trash.
#[tauri::command]
pub async fn put_back(app: AppHandle, ids: Vec<u64>) -> Out<String> {
    blocking(move || {
        let items: Vec<Moved> = history_of(&app)?.into_iter().filter(|e| ids.contains(&e.id)).flat_map(|e| e.items).filter(Moved::there).collect();
        if items.is_empty() {
            return Err("None of it is in the Trash any more.".into());
        }
        Ok(back(&app, items))
    }).await
}

/// Puts back single things Cleanflow moved, by where they are in the Trash.
#[tauri::command]
pub async fn trash_back(app: AppHandle, paths: Vec<String>) -> Out<String> {
    blocking(move || {
        let known = moved_here(&app)?;
        Ok(back(&app, paths.iter().filter_map(|p| known.get(p).cloned()).collect()))
    }).await
}

/// What Cleanflow moved that is still in the Trash, by where it is there. The newest move wins.
fn moved_here(app: &AppHandle) -> Out<HashMap<String, Moved>> {
    Ok(history_of(app)?.into_iter().flat_map(|e| e.items).filter(Moved::there).map(|m| (m.to.clone(), m)).collect())
}

#[derive(Serialize)]
pub struct Binned {
    path: String,
    name: String,
    /// Finder does not always know how big a folder is.
    size: Option<u64>,
    /// Where it came from, when Cleanflow moved it.
    from: Option<String>,
}

#[derive(Serialize)]
pub struct Bin {
    items: Vec<Binned>,
    /// macOS lets Cleanflow into the Trash, so sizes are exact and single things can be deleted.
    open: bool,
    /// Everything in the Trash is listed, not only what Cleanflow moved there.
    all: bool,
}

const NO_FINDER: &str = "Cleanflow could not reach the Trash. Allow it to control Finder under System Settings, Privacy & Security, Automation, then try again.";

/// Finder may always look in the Trash, so it is asked when macOS keeps Cleanflow out. It can take Finder
/// half a minute for each question, and it does nothing else meanwhile. So it gets one, and only on request.
fn finder_trash() -> Out<Vec<(String, String, Option<u64>)>> {
    let mut c = command("/usr/bin/osascript");
    c.args(["-l", "JavaScript", "-e", "JSON.stringify(Application('Finder').trash.items.url())"]);
    let text = output(c).map_err(|e| if e == jobs::CANCELLED { e } else if e.contains("-1743") { NO_FINDER.into() } else { format!("Finder did not answer. {e}") })?;
    let urls: Vec<Option<String>> = serde_json::from_str(text.trim()).map_err(|e| e.to_string())?;
    Ok(urls.into_iter().flatten().filter_map(|u| {
        let path = tauri::Url::parse(&u).ok()?.to_file_path().ok()?.to_string_lossy().trim_end_matches('/').to_string();
        Some((path.clone(), file_name(&path), None))
    }).collect())
}

#[tauri::command]
pub async fn trash_list(app: AppHandle, ask: bool) -> Out<Bin> {
    looking("trash", move || {
        let bin = home()?.join(".Trash");
        let known = moved_here(&app)?;
        let direct = std::fs::read_dir(&bin);
        let open = direct.is_ok();
        let found: Vec<(String, String, Option<u64>)> = match direct {
            Ok(dir) => {
                let paths: Vec<PathBuf> = dir.flatten().map(|e| e.path()).filter(|p| p.file_name().is_some_and(|n| n != ".DS_Store")).collect();
                let total = paths.len();
                paths.into_iter().enumerate().take_while(|_| !jobs::stopped()).map(|(n, p)| {
                    let path = p.to_string_lossy().into_owned();
                    let name = file_name(&path);
                    tell(&app, "trash", "Measuring", n, total, &name);
                    (path, name, Some(size_of(&p)))
                }).collect()
            }
            Err(_) if ask => finder_trash()?,
            Err(_) => known.values().map(|m| (m.to.clone(), file_name(&m.to), Some(m.size))).collect(),
        };
        let mut items: Vec<Binned> = found.into_iter().map(|(path, name, size)| {
            let mine = known.get(&path);
            Binned { size: size.or(mine.map(|m| m.size)), from: mine.map(|m| m.from.clone()), path, name }
        }).collect();
        items.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase())));
        app.state::<Seen>().0.lock().unwrap().insert("trash".into(), (Instant::now(), items.iter().map(|i| PathBuf::from(&i.path)).collect()));
        Ok(Bin { items, open, all: open || ask })
    }).await
}

/// Deletes single things from the Trash for good. Only what the Trash screen listed, and only inside the Trash.
#[tauri::command]
pub async fn trash_erase(app: AppHandle, paths: Vec<String>) -> Out<Removed> {
    blocking(move || {
        let home = home()?;
        let listed = {
            let seen = app.state::<Seen>();
            let map = seen.0.lock().unwrap();
            map.get("trash").filter(|(at, _)| at.elapsed() < FRESH).map(|(_, set)| set.clone()).ok_or("That list is old. Refresh it first.")?
        };
        let mut done = Removed { count: 0, bytes: 0, failed: Vec::new() };
        let total = paths.len();
        for (n, path) in paths.into_iter().enumerate() {
            let at = PathBuf::from(&path);
            tell(&app, "trash", "Deleting", n, total, &file_name(&path));
            let size = size_of(&at);
            let result = if listed.contains(&at) { safety::erase(&at, &home) } else { Err("not in the list".into()) };
            match result {
                Ok(()) => {
                    done.count += 1;
                    done.bytes += size;
                }
                Err(reason) => done.failed.push(Failed { path, reason }),
            }
        }
        Ok(done)
    }).await
}

/// Empties the whole Trash for good, through Finder. The screen asks first.
#[tauri::command]
pub async fn trash_empty() -> Out<()> {
    blocking(|| {
        let mut c = command("/usr/bin/osascript");
        c.args(["-e", "with timeout of 7200 seconds", "-e", "tell application \"Finder\" to if (count items of trash) > 0 then empty trash", "-e", "end timeout"]);
        output(c).map(drop).map_err(|e| if e.contains("-1743") { NO_FINDER.into() } else if e.contains("-128") { "Finder was told not to empty the Trash. Nothing was deleted.".into() } else { format!("Finder could not empty the Trash. {e}") })
    }).await
}

/// The place in System Settings where the person can let Cleanflow into the Trash.
#[tauri::command]
pub fn open_disk_access() -> Out<()> {
    let mut c = command("/usr/bin/open");
    c.arg("x-apple.systempreferences:com.apple.preference.security?Privacy_AllFiles");
    output(c).map(drop)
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

/// Snapshots on the disk. Files deleted after one was taken keep using space until it goes.
#[derive(Serialize)]
pub struct Snapshot {
    name: String,
    /// The app that made it, in words.
    owner: String,
    /// When Time Machine made it, as 2026-12-23-130412. Only these can be deleted here.
    date: Option<String>,
}

fn snapshot_date(name: &str) -> Option<String> {
    let date = name.strip_prefix("com.apple.TimeMachine.")?.strip_suffix(".local")?;
    let shape = date.len() == 17 && date.bytes().enumerate().all(|(i, b)| if matches!(i, 4 | 7 | 10) { b == b'-' } else { b.is_ascii_digit() });
    shape.then(|| date.to_string())
}

fn snapshots_in(text: &str) -> Vec<Snapshot> {
    text.lines()
        .filter_map(|l| l.trim().trim_start_matches(['|', ' ']).strip_prefix("Name:"))
        .map(|n| n.trim().to_string())
        // macOS keeps its own update snapshots, and they hold no deleted files.
        .filter(|n| !n.is_empty() && !n.starts_with("com.apple.os.update"))
        .map(|name| {
            let owner = match name.as_str() {
                n if n.starts_with("com.apple.TimeMachine") => "Time Machine".to_string(),
                n if n.starts_with("com.synology.activebackup") => "Synology Active Backup".to_string(),
                n => n.split('.').nth(1).unwrap_or(n).to_string(),
            };
            Snapshot { date: snapshot_date(&name), name, owner }
        })
        .collect()
}

fn snapshots_now() -> Out<Vec<Snapshot>> {
    let mut c = command("/usr/sbin/diskutil");
    c.args(["apfs", "listSnapshots", "/System/Volumes/Data"]);
    Ok(snapshots_in(&output(c)?))
}

#[tauri::command]
pub async fn snapshots() -> Out<Vec<Snapshot>> {
    blocking(snapshots_now).await
}

fn free_space() -> u64 {
    let mut c = command("/bin/df");
    c.args(["-k", "/System/Volumes/Data"]);
    output(c).ok().and_then(|t| t.lines().nth(1)?.split_whitespace().nth(3)?.parse::<u64>().ok()).unwrap_or(0) * 1024
}

/// Deletes local Time Machine snapshots for good. The screen asks first. Backups on another drive are never touched.
#[tauri::command]
pub async fn snapshots_delete(app: AppHandle, dates: Vec<String>) -> Out<Removed> {
    blocking(move || {
        let here: HashSet<String> = snapshots_now()?.into_iter().filter_map(|s| s.date).collect();
        let before = free_space();
        let mut done = Removed { count: 0, bytes: 0, failed: Vec::new() };
        let total = dates.len();
        for (n, date) in dates.into_iter().enumerate() {
            tell(&app, "snapshots", "Deleting", n, total, &date);
            if !here.contains(&date) {
                done.failed.push(Failed { path: date, reason: "no longer there".into() });
                continue;
            }
            let mut c = command("/usr/bin/tmutil");
            c.args(["deletelocalsnapshots", &date]);
            match output(c) {
                Ok(_) => done.count += 1,
                Err(e) => done.failed.push(Failed { path: date, reason: e.lines().next().unwrap_or("macOS did not say why").to_string() }),
            }
        }
        done.bytes = free_space().saturating_sub(before);
        Ok(done)
    }).await
}

/// Lets the person pick a file or folder to keep, in the usual macOS window. `None` when they cancel.
#[tauri::command]
pub async fn pick_path(app: AppHandle) -> Out<Option<String>> {
    let (send, wait) = std::sync::mpsc::channel();
    app.run_on_main_thread(move || {
        let picked = objc2::MainThreadMarker::new().and_then(|main| {
            let panel = objc2_app_kit::NSOpenPanel::openPanel(main);
            panel.setCanChooseFiles(true);
            panel.setCanChooseDirectories(true);
            panel.setAllowsMultipleSelection(false);
            panel.setPrompt(Some(&NSString::from_str("Always keep")));
            (panel.runModal() == objc2_app_kit::NSModalResponseOK).then(|| panel.URL())?.and_then(|u| u.path()).map(|p| p.to_string())
        });
        let _ = send.send(picked);
    }).map_err(|e| e.to_string())?;
    let home = home()?;
    blocking(move || Ok(wait.recv().map_err(|e| e.to_string())?.map(|p| short(&p, &home)))).await
}

/// An app's own icon as a small PNG, kept in the cache folder so it is only converted once.
#[tauri::command]
pub async fn app_icon(app: AppHandle, path: String) -> Out<String> {
    blocking(move || {
        let bundle = Path::new(&path);
        if !path.ends_with(".app") || !bundle.is_absolute() {
            return Err("not an app".into());
        }
        let info = plist::Value::from_file(bundle.join("Contents/Info.plist")).map_err(|e| e.to_string())?;
        let named = info.as_dictionary().and_then(|d| d.get("CFBundleIconFile")).and_then(|v| v.as_string()).ok_or("no icon")?;
        let mut icon = bundle.join("Contents/Resources").join(file_name(named));
        if icon.extension().is_none_or(|e| e != "icns") {
            icon = PathBuf::from(format!("{}.icns", icon.display()));
        }
        let changed = icon.metadata().and_then(|m| m.modified()).map_err(|e| e.to_string())?;
        let mut hash = std::hash::DefaultHasher::new();
        std::hash::Hash::hash(&(&path, changed), &mut hash);
        let dir = app.path().app_cache_dir().map_err(|e| e.to_string())?.join("icons");
        std::fs::create_dir_all(&dir).map_err(|e| e.to_string())?;
        let png = dir.join(format!("{:x}.png", std::hash::Hasher::finish(&hash)));
        if !png.is_file() {
            let mut c = command("/usr/bin/sips");
            c.args(["-s", "format", "png", "-Z", "72"]).arg(&icon).arg("--out").arg(&png);
            output(c)?;
        }
        let bytes = std::fs::read(&png).map_err(|e| e.to_string())?;
        Ok(format!("data:image/png;base64,{}", base64::engine::general_purpose::STANDARD.encode(bytes)))
    }).await
}

#[tauri::command]
pub async fn apps(app: AppHandle) -> Out<String> {
    looking("apps", move || {
        let mut c = command("/bin/bash");
        let root = engine(&app)?;
        let script = [root.join("bin/uninstall.sh"), root.join("../../bin/uninstall.sh")];
        let script = script.iter().find(|p| p.is_file()).ok_or("The engine is missing.")?;
        c.arg(script).arg("--list");
        let list = output(c)?;
        remember(&app, &trace::installed(&home()?, ""));
        let mut list: serde_json::Value = serde_json::from_str(&list).map_err(|e| e.to_string())?;
        last_opened(list.as_array_mut().map(Vec::as_mut_slice).unwrap_or_default());
        Ok(list.to_string())
    }).await
}

/// Adds when each app was last opened. An app that is open now counts as used now.
fn last_opened(apps: &mut [serde_json::Value]) {
    let paths: Vec<PathBuf> = apps.iter().map(|a| PathBuf::from(a["path"].as_str().unwrap_or("/"))).collect();
    let mut c = command("/bin/ps");
    c.args(["-Axo", "comm="]);
    let running = output(c).unwrap_or_default();
    for ((app, path), (_, used)) in apps.iter_mut().zip(&paths).zip(forgotten::dates(&paths)) {
        let inside = format!("{}/", path.display());
        app["used"] = used.into();
        app["open"] = running.lines().any(|l| l.starts_with(&inside)).into();
    }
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

/// What starts by itself. Files whose program is gone may be moved to the Trash from here, if they are this person's own.
#[tauri::command]
pub async fn startup(app: AppHandle) -> Out<Vec<startup::Helper>> {
    blocking(move || {
        let home = home()?;
        let list = startup::list(&home)?;
        let mine = home.join("Library/LaunchAgents");
        let gone = list.iter().filter(|h| h.gone).map(|h| PathBuf::from(&h.path)).filter(|p| p.starts_with(&mine)).collect();
        app.state::<Seen>().0.lock().unwrap().insert("startup".into(), (Instant::now(), gone));
        Ok(list)
    }).await
}

#[tauri::command]
pub async fn set_startup(label: String, on: bool) -> Out<()> {
    blocking(move || startup::set(&home()?, &label, on)).await
}

#[tauri::command]
pub async fn login_items() -> Out<Vec<(String, String)>> {
    looking("logins", startup::logins).await
}

/// The place in System Settings that lists login and background items.
#[tauri::command]
pub fn open_login_settings() -> Out<()> {
    let mut c = command("/usr/bin/open");
    c.arg("x-apple.systempreferences:com.apple.LoginItems-Settings.extension");
    output(c).map(drop)
}

/// The only engine tasks offered: they look and report, or clear a picture cache macOS makes again.
/// The rest change settings, edit macOS databases or delete files for good, so they stay out.
const TASKS: &[(&str, &str, &str)] = &[
    ("login_items_audit", "Check login items", "Looks for apps set to open at login that are no longer on this Mac. It only reports; you turn them off in System Settings."),
    ("launch_agents_cleanup", "Check background helpers", "Looks for background helpers whose program is gone. It only reports; nothing is changed."),
    ("cache_refresh", "Refresh Finder previews", "Clears the stored Quick Look previews and icons in your home folder. macOS makes them again. This can fix wrong icons."),
];

#[tauri::command]
pub async fn optimize_list(app: AppHandle) -> Out<Vec<(String, String, String)>> {
    blocking(move || {
        let text = adapter(&app, &["optimize-list"])?;
        let there: Vec<&str> = rows(&text).filter_map(|r| r.first().copied()).collect();
        Ok(TASKS.iter().filter(|t| there.contains(&t.0)).map(|t| (t.0.into(), t.1.into(), t.2.into())).collect())
    }).await
}

#[tauri::command]
pub async fn optimize_run(app: AppHandle, action: String) -> Out<String> {
    blocking(move || {
        if !TASKS.iter().any(|t| t.0 == action) {
            return Err("Unknown task.".into());
        }
        adapter(&app, &["optimize-run", &action, "run"])
    }).await
}

#[tauri::command]
pub async fn analyze(app: AppHandle, path: Option<String>) -> Out<String> {
    looking("analyze", move || {
        let home = home()?;
        let never = never_of(&settings_of(&app)?, &home);
        let at = path.map(PathBuf::from).unwrap_or_else(|| home.clone());
        if !at.is_absolute() || !at.is_dir() {
            return Err("That folder is not there.".into());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut c = command(&exe.with_file_name("cleanflow-analyze").to_string_lossy());
        c.arg("--json").arg(&at);
        let text = output(c)?;
        // Anything listed here may be chosen for the Trash, subject to the same checks.
        let mut listed: serde_json::Value = serde_json::from_str(&text).map_err(|e| e.to_string())?;
        let mut set = HashSet::new();
        for e in listed["entries"].as_array_mut().into_iter().flatten() {
            let Some(path) = e["path"].as_str().map(PathBuf::from) else { continue };
            // The map shows where space goes, so these stay listed, without a Trash button.
            if safety::refusal(&path, &home, &never).is_some() {
                e["stays"] = true.into();
            } else {
                set.insert(path);
            }
        }
        let text = listed.to_string();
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
    fn names_who_holds_deleted_files() {
        let text = "Snapshots for disk3s1 (2 found)\n|\n+-- BC88\n|   Name:        com.synology.activebackup.EM1\n|   Purgeable:   Yes\n+-- AA\n    Name:        com.apple.os.update-DEAD\n    XID: 1\n";
        let found = super::snapshots_in(text);
        assert_eq!(found.len(), 1);
        assert_eq!(found[0].owner, "Synology Active Backup");
        assert_eq!(found[0].date, None);
    }

    #[test]
    fn only_a_time_machine_date_can_be_deleted() {
        assert_eq!(super::snapshot_date("com.apple.TimeMachine.2026-12-23-181937.local").as_deref(), Some("2026-12-23-181937"));
        for bad in ["com.apple.TimeMachine.2026-12-23.local", "com.apple.TimeMachine./.local", "com.apple.TimeMachine.2026-12-23-181937", "com.apple.os.update-2026", "com.synology.activebackup.EM1", "com.apple.TimeMachine.2026-12-23-18193x.local"] {
            assert_eq!(super::snapshot_date(bad), None, "{bad}");
        }
    }

    #[test]
    fn space_counts_as_freed_only_when_it_left_the_trash_for_good() {
        use std::os::unix::fs::MetadataExt;
        let dir = std::env::temp_dir().join(format!("cf-fate-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = |name: &str| { std::fs::write(dir.join(name), "x").unwrap(); (dir.join(name).to_string_lossy().into_owned(), dir.join(name).metadata().unwrap().ino()) };
        let none = |name: &str| dir.join(name).to_string_lossy().into_owned();
        let (there, a) = file("in the trash");
        let (home, b) = file("home again");
        let mut said = std::collections::HashSet::new();
        said.insert((none("t3"), Some(3)));
        let fate = |from: &str, to: &str, ino| super::fate(&super::Moved { from: from.into(), to: to.into(), size: 7, ino }, &said);
        assert_eq!(fate(&none("f"), &there, Some(a)), (7, 0));
        assert_eq!(fate(&home, &none("t"), Some(b)), (0, 0));
        assert_eq!(fate(&none("f"), &none("t3"), Some(3)), (0, 0));
        assert_eq!(fate(&none("f"), &none("t"), Some(4)), (0, 7));
        // A cache its app made again is a new file, so the old one did go.
        assert_eq!(fate(&home, &none("t"), Some(b + 1_000_000)), (0, 7));
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn unknown_caches_are_found_but_not_apples() {
        let home = std::env::temp_dir().join(format!("cf-caches-{}", std::process::id()));
        for name in ["dev.some.app", "Known", "com.apple.HomeKit", "CloudKit", "tiny"] {
            let dir = home.join("Library/Caches").join(name);
            std::fs::create_dir_all(&dir).unwrap();
            std::fs::write(dir.join("x"), vec![1u8; if name == "tiny" { 10 } else { 6_000_000 }]).unwrap();
        }
        let known = [home.join("Library/Caches/Known/x").to_string_lossy().into_owned()];
        let found = super::other_caches(&home, &known);
        assert_eq!(found.len(), 1);
        assert!(found[0].0.ends_with("dev.some.app"));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_cache_names_its_app() {
        assert_eq!(super::owner("/Users/a/Library/Caches/com.spotify.client/Data"), Some("com.spotify.client"));
        assert_eq!(super::owner("/Users/a/Library/Containers/com.apple.geod/Data/tmp/x"), Some("com.apple.geod"));
        assert_eq!(super::owner("/Users/a/Library/Caches/Figma"), None);
        assert_eq!(super::owner("/Users/a/.npm/_logs/x"), None);
        assert_eq!(super::open_app("nobody.has.this.id"), None);
    }

    #[test]
    fn reads_the_preview_list() {
        let found = super::parse_clean_list("# notes\n\n=== Browsers ===\n/a/b  # 1.5MB\n/c # d  # size unknown\nnot a path\n");
        assert_eq!(found, vec![("/a/b".into(), "Browsers".into(), 1_500_000), ("/c # d".into(), "Browsers".into(), 0)]);
    }
}
