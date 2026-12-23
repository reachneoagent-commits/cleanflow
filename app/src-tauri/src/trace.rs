//! Finds everything an app left on this Mac, whether or not the app is still here.
//! The engine knows the Library folders; this adds the home folder, other tools and apps already deleted.
//! Looks only.

use std::collections::{BTreeMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};

use crate::jobs;

pub const HOME: &str = "Home folder";
pub const DATA: &str = "App data";
pub const SETTINGS: &str = "Settings";
pub const CACHES: &str = "Caches and logs";
pub const HELPERS: &str = "Background helpers";
pub const ADDED: &str = "Added to other tools";
pub const SYSTEM: &str = "Shared by all users";
pub const MENTIONS: &str = "Mentions";

/// Library folders where apps keep things under their own name or bundle ID.
const LIBRARY: &[(&str, &str)] = &[
    ("Application Support", DATA), ("Containers", DATA), ("Group Containers", DATA), ("Application Scripts", DATA),
    ("WebKit", DATA), ("HTTPStorages", DATA), ("Cookies", DATA),
    ("Preferences", SETTINGS), ("Preferences/ByHost", SETTINGS), ("Saved Application State", SETTINGS),
    ("Caches", CACHES), ("Logs", CACHES), ("LaunchAgents", HELPERS),
];
const SHARED_LIBRARY: &[&str] = &[
    "Application Support", "Caches", "Logs", "Preferences", "LaunchAgents", "LaunchDaemons", "PrivilegedHelperTools",
];
/// AI tools that other apps add skills to.
const SKILL_HOSTS: &[&str] = &[".claude", ".codex", ".agents", ".hermes", ".gemini", ".cursor", ".copilot"];
const SHELL_FILES: &[&str] = &[".zshrc", ".zprofile", ".zshenv", ".bash_profile", ".bashrc", ".profile"];
/// Too common to prove a folder belongs to one app.
const COMMON: &[&str] = &[
    "agent", "agents", "android", "application", "applications", "backup", "bash", "cache", "caches", "cargo", "client",
    "code", "common", "conda", "config", "crashreporter", "data", "default", "desktop", "developer", "docker", "documents",
    "downloads", "electron", "extension", "files", "gateway", "framework", "github", "gradle", "group", "helper", "home", "install", "installer",
    "java", "launcher", "library", "local", "macos", "main", "manager", "media", "models", "modules", "movies", "music",
    "node", "nodemodules", "notes", "plugin", "widget", "widgets", "daemon", "pictures", "player", "preferences", "projects", "public", "python", "server",
    "service", "settings", "setup", "share", "shared", "sites", "system", "temp", "test", "tools", "trash", "update",
    "updater", "user", "users", "utilities", "work",
];

/// Parts many apps are built with. Their files say nothing about which app is gone.
const PARTS: &[&str] = &[
    "org.cups", "org.python", "io.sentry", "org.sparkle-project", "com.github.electron", "com.onevcat", "com.crashlytics",
    "com.plausiblelabs", "com.bugsnag", "com.microsoft.appcenter", "com.oracle.java",
];

/// Lower case letters and digits only, so "Maestro Studio", "maestro-studio" and ".maestro_studio" agree.
pub fn plain(name: &str) -> String {
    name.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect()
}

/// A name long and unusual enough to tie a folder to one app.
pub fn telling(name: &str) -> bool {
    let p = plain(name);
    p.chars().count() >= 4 && !COMMON.contains(&p.as_str()) && !p.chars().all(|c| c.is_ascii_digit())
}

fn reverse_dns(id: &str) -> bool {
    let parts: Vec<&str> = id.split('.').collect();
    let first = parts[0].to_lowercase();
    // Most IDs have three parts. Two, as in "computer.pinokio", need a first part that is plainly a domain.
    let known = ["com", "net", "org", "io", "ai", "app", "dev", "me", "co", "md", "us", "de", "info", "group", "computer", "tech", "studio"].contains(&first.as_str());
    (parts.len() >= 3 || (parts.len() == 2 && known))
        && parts.iter().all(|p| !p.is_empty() && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'))
        && ((2..=3).contains(&first.len()) || known)
}

fn apple(id: &str) -> bool {
    let id = id.to_lowercase();
    let id = id.strip_prefix("group.").unwrap_or(&id);
    id == "com.apple" || id.starts_with("com.apple.") || id.starts_with("systemgroup.")
}

/// Who made it: "com.google", or "io.github.someone" where the first two parts are only a host.
fn maker(id: &str) -> String {
    let id = id.to_lowercase();
    let host = ["io.github.", "com.github.", "com.electron.", "app.local."].iter().any(|h| id.starts_with(h));
    id.split('.').take(if host { 3 } else { 2 }).collect::<Vec<_>>().join(".")
}

#[derive(Serialize, Deserialize, Clone, Default, Debug)]
pub struct App {
    pub name: String,
    pub bundle: String,
    pub path: String,
    /// Other names the app gives itself.
    #[serde(default)]
    pub names: Vec<String>,
}

impl App {
    /// Reads an app's own Info.plist.
    pub fn read(path: &Path) -> Option<App> {
        let info = plist::Value::from_file(path.join("Contents/Info.plist")).ok()?;
        let info = info.as_dictionary()?;
        let get = |k: &str| info.get(k).and_then(|v| v.as_string()).unwrap_or_default().trim().to_string();
        let name = path.file_stem()?.to_string_lossy().into_owned();
        let mut names = vec![get("CFBundleName"), get("CFBundleDisplayName"), get("CFBundleExecutable")];
        names.retain(|n| !n.is_empty() && *n != name);
        names.dedup();
        Some(App { name, bundle: get("CFBundleIdentifier"), path: path.to_string_lossy().into_owned(), names })
    }

    pub fn keys(&self) -> HashSet<String> {
        std::iter::once(&self.name).chain(&self.names).filter(|n| telling(n)).map(|n| plain(n)).collect()
    }
}

pub struct Found {
    pub path: PathBuf,
    pub place: &'static str,
    pub why: String,
    /// Clearly the app's own, by its bundle ID or in a folder kept for app files.
    pub sure: bool,
}

fn children(dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    entries.flatten().map(|e| (e.file_name().to_string_lossy().into_owned(), e.path())).collect()
}

/// The name without the endings macOS and updaters add.
fn stem(name: &str) -> &str {
    [".plist", ".savedState", ".binarycookies", ".ShipIt"].iter().find_map(|s| name.strip_suffix(s)).unwrap_or(name)
}

fn has_id(entry: &str, id: &str) -> bool {
    let (entry, id) = (stem(entry).to_lowercase(), id.to_lowercase());
    // "TEAMID.com.maker.app" and "group.com.maker.app" carry the ID at the end; helpers add to it.
    entry == id || entry.starts_with(&format!("{id}.")) || entry.ends_with(&format!(".{id}"))
}

/// Everything tied to `app`, apart from the app itself.
pub fn trace(app: &App, home: &Path) -> Vec<Found> {
    let keys = app.keys();
    let id = Some(app.bundle.as_str()).filter(|b| reverse_dns(b) && !apple(b));
    let named = |n: &str| keys.contains(&plain(stem(n)));
    let by_id = |n: &str| id.is_some_and(|id| has_id(n, id));
    let mut found: Vec<Found> = Vec::new();
    let mut add = |path: PathBuf, place, why: String, sure| {
        if !found.iter().any(|f| path.starts_with(&f.path)) {
            found.push(Found { path, place, why, sure });
        }
    };

    for (dir, place) in LIBRARY {
        for (name, path) in children(&home.join("Library").join(dir)) {
            let shared = *dir == "Group Containers";
            if by_id(&name) {
                add(path, place, if shared { "Shared folder. Another app may use it." } else { "Carries the app's own ID." }.into(), !shared);
            } else if named(&name) {
                add(path, place, "Carries the app's name.".into(), !shared);
            } else if *dir == "LaunchAgents" && !app.path.is_empty() && holds(&path, &format!("{}/", app.path)) {
                add(path, place, "Starts something inside the app.".into(), true);
            }
        }
    }
    for (name, path) in children(home) {
        if named(&name) && path.symlink_metadata().is_ok_and(|m| m.is_dir()) && !home_folder(&name) {
            add(path, HOME, "Named after the app, straight in your home folder. It can hold things you made or downloaded with it.".into(), false);
        }
    }
    for (dir, place) in [(".config", SETTINGS), (".cache", CACHES), (".local/share", DATA), (".local/state", DATA)] {
        for (name, path) in children(&home.join(dir)) {
            if named(&name) || by_id(&name) {
                add(path, place, "Carries the app's name.".into(), place == CACHES);
            }
        }
    }
    for (name, path) in children(&home.join("Documents")) {
        if named(&name) {
            add(path, HOME, "Named after the app, in your Documents. It probably holds your own files.".into(), false);
        }
    }
    for host in SKILL_HOSTS {
        for (name, path) in children(&home.join(host).join("skills")) {
            if managed_by(&path).is_some_and(|m| keys.contains(&m)) {
                add(path, ADDED, format!("The \u{201c}{name}\u{201d} skill. {} put it there and marked it as its own.", app.name), true);
            }
        }
    }
    // An app can keep its folder anywhere; its settings say where.
    for (name, dir) in children(&home.join("Library/Application Support")) {
        if named(&name) || by_id(&name) {
            for path in told_folders(&dir, home, &keys) {
                add(path, HOME, "The app's own settings point here.".into(), false);
            }
        }
    }
    for dir in SHARED_LIBRARY {
        for (name, path) in children(&Path::new("/Library").join(dir)) {
            if by_id(&name) || named(&name) {
                add(path, SYSTEM, String::new(), false);
            }
        }
    }
    let homes: Vec<PathBuf> = found.iter().filter(|f| f.place == HOME).map(|f| f.path.clone()).collect();
    for file in SHELL_FILES {
        let path = home.join(file);
        let Ok(text) = std::fs::read_to_string(&path) else { continue };
        let lines: Vec<String> = text.lines().enumerate()
            .filter(|(_, l)| homes.iter().any(|h| mentions(l, h, home)))
            .map(|(n, _)| (n + 1).to_string()).collect();
        if !lines.is_empty() {
            let which = if lines.len() == 1 { format!("Line {} points", lines[0]) } else { format!("Lines {} point", lines.join(", ")) };
            found.push(Found { path, place: MENTIONS, why: format!("{which} to this app. Take it out by hand if you remove the app."), sure: false });
        }
    }
    found
}

/// Whether `line` names `folder` itself, not just a longer name that starts the same way.
fn mentions(line: &str, folder: &Path, home: &Path) -> bool {
    let Ok(rest) = folder.strip_prefix(home) else { return false };
    let rest = rest.display();
    [folder.display().to_string(), format!("$HOME/{rest}"), format!("${{HOME}}/{rest}"), format!("~/{rest}")].iter().any(|p| {
        line.match_indices(p.as_str()).any(|(at, _)| {
            line[at + p.len()..].chars().next().is_none_or(|c| !(c.is_alphanumeric() || c == '-' || c == '_' || c == '.'))
        })
    })
}

/// Home folders macOS or many tools share, whatever an app is called.
pub fn home_folder(name: &str) -> bool {
    const SHARED: &[&str] = &[
        "desktop", "documents", "downloads", "library", "movies", "music", "pictures", "public", "applications", "sites",
        ".local", ".cache", ".config", ".npm", ".cargo", ".rustup", ".gradle", ".docker", ".android", ".conda", ".trash",
        ".cups", ".zsh_sessions", ".bash_sessions",
    ];
    SHARED.contains(&name.to_lowercase().as_str())
}

/// The app a skill folder says it belongs to, from a marker such as `.pinokio-managed.json`.
pub fn managed_by(skill: &Path) -> Option<String> {
    if !skill.symlink_metadata().ok()?.is_dir() {
        return None;
    }
    children(skill).into_iter().find_map(|(name, path)| {
        let who = name.strip_prefix('.')?.strip_suffix("-managed.json")?.to_string();
        let marker: serde_json::Value = serde_json::from_str(&std::fs::read_to_string(path).ok()?).ok()?;
        (plain(marker["manager"].as_str()?) == plain(&who)).then(|| plain(&who))
    })
}

fn holds(file: &Path, text: &str) -> bool {
    file.metadata().is_ok_and(|m| m.is_file() && m.len() < 1_000_000)
        && std::fs::read(file).is_ok_and(|b| b.windows(text.len()).any(|w| w == text.as_bytes()))
}

/// Existing folders in home that an app's own JSON settings name, and that carry the app's name.
fn told_folders(dir: &Path, home: &Path, keys: &HashSet<String>) -> Vec<PathBuf> {
    fn walk(v: &serde_json::Value, out: &mut Vec<String>) {
        match v {
            serde_json::Value::String(s) => out.push(s.clone()),
            serde_json::Value::Array(a) => a.iter().for_each(|v| walk(v, out)),
            serde_json::Value::Object(o) => o.values().for_each(|v| walk(v, out)),
            _ => {}
        }
    }
    let mut texts = Vec::new();
    for (name, path) in children(dir) {
        if name.ends_with(".json") && path.metadata().is_ok_and(|m| m.len() < 1_000_000) {
            if let Some(v) = std::fs::read_to_string(&path).ok().and_then(|t| serde_json::from_str(&t).ok()) {
                walk(&v, &mut texts);
            }
        }
    }
    texts.into_iter().map(PathBuf::from).filter(|p| {
        p.starts_with(home) && !p.starts_with(home.join("Library")) && p.is_dir()
            && !p.components().any(|c| matches!(c, std::path::Component::ParentDir))
            && p.file_name().is_some_and(|n| keys.contains(&plain(&n.to_string_lossy())))
    }).collect()
}

fn bundles(dir: &Path, depth: u8, out: &mut Vec<PathBuf>) {
    for (name, path) in children(dir) {
        if name.ends_with(".app") {
            out.push(path);
        } else if depth > 0 && !name.starts_with('.') && path.symlink_metadata().is_ok_and(|m| m.is_dir()) {
            bundles(&path, depth - 1, out);
        }
    }
}

/// Every app on this Mac. `spotlight` adds apps kept in unusual places.
pub fn installed(home: &Path, spotlight: &str) -> Vec<App> {
    let mut paths = Vec::new();
    for dir in [PathBuf::from("/Applications"), home.join("Applications"), PathBuf::from("/System/Applications"), PathBuf::from("/System/Library/CoreServices")] {
        bundles(&dir, 2, &mut paths);
    }
    paths.extend(spotlight.lines().filter(|l| l.ends_with(".app")).map(PathBuf::from));
    let mut had = HashSet::new();
    paths.into_iter()
        // Reading an app kept in a cloud folder could download it, so its name alone is used.
        .filter(|p| !p.components().any(|c| c.as_os_str() == ".Trash" || c.as_os_str() == "CloudStorage") && had.insert(p.clone()))
        .filter(|p| !inside_own_folder(p, home))
        .filter_map(|p| App::read(&p)).collect()
}

/// `~/thing/Applications/Thing.app` is part of what Thing left, not a sign that it is installed.
fn inside_own_folder(app: &Path, home: &Path) -> bool {
    let (Ok(rest), Some(name)) = (app.strip_prefix(home), app.file_stem()) else { return false };
    let name = plain(&name.to_string_lossy());
    let mut parts: Vec<String> = rest.components().map(|c| plain(&c.as_os_str().to_string_lossy())).collect();
    parts.pop();
    parts.contains(&name)
}

/// Command-line tools on this Mac. Many keep app-like data without being an app.
pub fn commands(home: &Path) -> HashSet<String> {
    [PathBuf::from("/opt/homebrew/bin"), "/usr/local/bin".into(), home.join(".local/bin"), home.join(".cargo/bin"), home.join(".bun/bin"), home.join("bin")]
        .iter().flat_map(|d| children(d)).map(|(n, _)| plain(&n)).filter(|n| n.chars().count() >= 4).collect()
}

/// Whether a login helper would still start something.
fn starts_something(agent: &Path) -> bool {
    let Some(info) = plist::Value::from_file(agent).ok().and_then(|v| v.into_dictionary()) else { return true };
    let first = info.get("Program").and_then(|v| v.as_string())
        .or_else(|| info.get("ProgramArguments")?.as_array()?.first()?.as_string());
    first.is_none_or(|p| !p.starts_with('/') || Path::new(p).exists())
}

/// Whether data under `id` or `name` may still be in use by an app that is here.
struct Here {
    ids: HashSet<String>,
    makers: HashSet<String>,
    names: HashSet<String>,
    tools: HashSet<String>,
}

impl Here {
    fn new(apps: &[App], tools: HashSet<String>) -> Here {
        Here {
            ids: apps.iter().map(|a| a.bundle.to_lowercase()).collect(),
            makers: apps.iter().filter(|a| reverse_dns(&a.bundle)).map(|a| maker(&a.bundle)).collect(),
            tools,
            names: apps.iter().flat_map(|a| std::iter::once(&a.name).chain(&a.names)).map(|n| plain(n)).filter(|n| n.chars().count() >= 3).collect(),
        }
    }
    fn id(&self, id: &str) -> bool {
        self.ids.contains(&id.to_lowercase()) || self.makers.contains(&maker(id)) || id.rsplit('.').next().is_some_and(|l| telling(l) && self.name(l))
    }
    fn name(&self, name: &str) -> bool {
        let p = plain(name);
        self.tools.contains(&p) || self.names.iter().any(|n| p.starts_with(n.as_str()) || (p.chars().count() >= 4 && n.starts_with(&p)))
    }
}

/// Folders every browser-based app makes, so a plain name in Application Support is known to be an app's.
fn app_shaped(dir: &Path) -> bool {
    ["Local Storage", "GPUCache", "Code Cache", "Local State", "Session Storage"].iter().filter(|n| dir.join(n).exists()).count() >= 2
}

/// Apps that are gone but left something behind. `known` are apps Cleanflow has listed before.
pub fn removed(home: &Path, here: &[App], known: &[App], tools: HashSet<String>) -> Vec<App> {
    let on = Here::new(here, tools);
    let mut gone: BTreeMap<String, App> = BTreeMap::new();
    for app in known {
        if !apple(&app.bundle) && !here.iter().any(|h| h.bundle == app.bundle || h.name == app.name) && !Path::new(&app.path).exists() {
            gone.insert(if telling(&app.name) { plain(&app.name) } else { app.bundle.to_lowercase() }, App { path: String::new(), ..app.clone() });
        }
    }
    let library = home.join("Library");
    for (name, path) in children(&library.join("Application Support")) {
        if !reverse_dns(&name) && telling(&name) && !on.name(&name) && app_shaped(&path) {
            gone.entry(plain(&name)).or_insert_with(|| App { name: name.clone(), ..App::default() });
        }
    }
    let mut ids: Vec<String> = Vec::new();
    for dir in ["Application Support", "Containers", "Caches", "HTTPStorages", "WebKit", "Saved Application State", "Preferences", "LaunchAgents"] {
        for (name, path) in children(&library.join(dir)) {
            let id = stem(&name);
            let part = PARTS.iter().any(|p| id.to_lowercase() == *p || id.to_lowercase().starts_with(&format!("{p}.")));
            if reverse_dns(id) && !apple(id) && !part && !on.id(id) {
                // Something that still runs is not a leftover, and neither is anything else its maker keeps.
                if dir == "LaunchAgents" && starts_something(&path) {
                    let by = maker(id);
                    ids.retain(|i| maker(i) != by);
                    continue;
                }
                ids.push(id.to_string());
            }
        }
    }
    // Shortest first, so "com.maker.app" takes in "com.maker.app.helper".
    ids.sort_by_key(|i| (i.len(), i.to_lowercase()));
    ids.dedup();
    for id in ids {
        if gone.values().any(|a| !a.bundle.is_empty() && has_id(&id, &a.bundle)) {
            continue;
        }
        // "com.maker.app" is better called by its maker.
        let parts: Vec<&str> = id.split('.').collect();
        let name = parts[1..].iter().rev().take(2).find(|p| telling(p)).map_or(id.as_str(), |p| p);
        if on.name(name) {
            continue;
        }
        let key = if telling(name) { plain(name) } else { id.to_lowercase() };
        let app = gone.entry(key).or_insert_with(|| App { name: name.into(), ..App::default() });
        if app.bundle.is_empty() {
            app.bundle = id.clone();
        }
    }
    gone.into_values().collect()
}

/// When anything directly inside was last changed, in seconds since 1970.
pub fn last_changed(paths: &[PathBuf]) -> u64 {
    let at = |p: &Path| p.symlink_metadata().and_then(|m| m.modified()).ok().and_then(|t| t.duration_since(UNIX_EPOCH).ok()).map_or(0, |d| d.as_secs());
    paths.iter().filter(|_| !jobs::stopped()).map(|p| children(p).iter().map(|(_, c)| at(c)).max().unwrap_or(0).max(at(p))).max().unwrap_or(0)
}

/// Whether `name` is an app that is still here.
pub fn still_here(name: &str, here: &[App]) -> Option<String> {
    here.iter().find(|a| a.keys().contains(&plain(name))).map(|a| a.name.clone())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fake(tag: &str, rels: &[&str]) -> PathBuf {
        let home = std::env::temp_dir().canonicalize().unwrap().join(format!("cf-trace-{tag}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for rel in rels {
            let p = home.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "x").unwrap();
        }
        home
    }

    #[test]
    fn finds_what_a_deleted_app_left() {
        let home = fake("gone", &[
            "Library/Application Support/Pinokio/Local Storage/x", "Library/Application Support/Pinokio/GPUCache/x",
            "Library/Preferences/computer.pinokio.plist", "Library/Caches/computer.pinokio.ShipIt/x",
            "pinokio/cache/x", ".pinokio/x", ".claude/skills/gepeto/SKILL.md", ".claude/skills/mine/SKILL.md",
            "pinokio-notes/x", "Documents/other/x", "elsewhere/Pinokio/x",
            "Library/Application Support/Zoomer/Local Storage/x", "Library/Application Support/Zoomer/GPUCache/x",
            "Library/Application Support/Odd/x", "Library/Preferences/com.apple.dock.plist", "Library/Preferences/com.maker.other.plist",
        ]);
        std::fs::write(home.join(".claude/skills/gepeto/.pinokio-managed.json"), r#"{"manager":"pinokio"}"#).unwrap();
        let told = home.join("elsewhere/Pinokio");
        std::fs::write(home.join("Library/Application Support/Pinokio/config.json"), serde_json::json!({ "home": told }).to_string()).unwrap();
        std::fs::write(home.join(".zshrc"), "a\nexport PATH=$HOME/pinokio/bin:$PATH\nb ~/pinokio-notes\n").unwrap();

        let here = [App { name: "Zoomer".into(), bundle: "com.maker.zoomer".into(), ..App::default() }];
        let gone = removed(&home, &here, &[], HashSet::new());
        assert_eq!(gone.iter().map(|a| (a.name.as_str(), a.bundle.as_str())).collect::<Vec<_>>(), [("Pinokio", "computer.pinokio")]);

        let found = trace(&gone[0], &home);
        let mut rels: Vec<String> = found.iter().filter_map(|f| f.path.strip_prefix(&home).ok()).map(|p| p.display().to_string()).collect();
        rels.sort();
        assert_eq!(rels, [
            ".claude/skills/gepeto", ".pinokio", ".zshrc", "Library/Application Support/Pinokio", "Library/Caches/computer.pinokio.ShipIt",
            "Library/Preferences/computer.pinokio.plist", "elsewhere/Pinokio", "pinokio",
        ]);
        assert!(found.iter().find(|f| f.place == MENTIONS).unwrap().why.starts_with("Line 2 "));
        assert!(found.iter().filter(|f| f.place == HOME).all(|f| !f.sure));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn common_names_and_makers_still_here_are_left_alone() {
        let home = fake("common", &[
            ".docker/config.json", ".local/share/x", "code/x", "Library/Application Support/Code/Local Storage/x",
            "Library/Preferences/com.google.oldthing.plist", "Library/Containers/com.nobody.app/x",
        ]);
        for name in ["Docker", "Local", "Code", "ABC"] {
            assert!(trace(&App { name: name.into(), ..App::default() }, &home).iter().all(|f| !f.path.starts_with(&home)), "{name}");
        }
        let here = [App { name: "Google Chrome".into(), bundle: "com.google.Chrome".into(), ..App::default() }];
        let gone: Vec<String> = removed(&home, &here, &[], HashSet::new()).into_iter().map(|a| a.bundle).collect();
        assert_eq!(gone, ["com.nobody.app"]);
        std::fs::remove_dir_all(&home).unwrap();
    }

    /// Looks at this Mac and prints what it sees: `cargo test this_mac -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn this_mac() {
        let home = PathBuf::from(std::env::var("HOME").unwrap());
        let began = std::time::Instant::now();
        let out = std::process::Command::new("/usr/bin/mdfind").arg("kMDItemContentType == 'com.apple.application-bundle'").output().unwrap();
        let here = installed(&home, &String::from_utf8_lossy(&out.stdout));
        println!("{} apps here", here.len());
        println!("listed in {:?}", began.elapsed());
        for app in removed(&home, &here, &[], commands(&home)) {
            let found = trace(&app, &home);
            println!("{} [{}] {} places", app.name, app.bundle, found.len());
            for f in found {
                if f.place == HOME {
                    println!("    unsaved projects inside: {:?}", crate::safety::unsaved_within(&f.path));
                }
                let rule = crate::safety::check_traced(&f.path, &home, &[]);
                println!("    {} | {} | {}", f.place, f.path.display(), rule.err().unwrap_or("may go".into()));
            }
        }
        println!("done in {:?}", began.elapsed());
    }

    #[test]
    fn what_still_runs_is_not_a_leftover() {
        let home = fake("runs", &["Library/Caches/ai.maker.thing/x", "Library/WebKit/com.electron.sometool/x", "Library/Caches/org.python.python/x"]);
        std::fs::create_dir_all(home.join("Library/LaunchAgents")).unwrap();
        for (id, program) in [("ai.maker.gateway", "/bin/sh"), ("com.gonemaker.oldhelper", "/Applications/Not Here.app/x")] {
            std::fs::write(home.join(format!("Library/LaunchAgents/{id}.plist")),
                format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>ProgramArguments</key><array><string>{program}</string></array></dict></plist>")).unwrap();
        }
        let gone: Vec<String> = removed(&home, &[], &[], HashSet::from(["sometool".to_string()])).into_iter().map(|a| a.bundle).collect();
        assert_eq!(gone, ["com.gonemaker.oldhelper"]);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn an_app_inside_its_own_leftovers_is_not_installed() {
        let home = Path::new("/Users/a");
        assert!(inside_own_folder(Path::new("/Users/a/pinokio/Applications/Pinokio.app"), home));
        assert!(!inside_own_folder(Path::new("/Users/a/Applications/Pinokio.app"), home));
        assert!(!inside_own_folder(Path::new("/Applications/Pinokio.app"), home));
    }
}
