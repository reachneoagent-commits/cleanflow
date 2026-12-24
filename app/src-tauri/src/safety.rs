//! What may be moved to the Trash, and the only code that moves it.

use std::path::{Component, Path, PathBuf};

/// Folders never touched, relative to the home folder. Settings can add more.
pub const PROTECTED: &[&str] = &[
    ".ssh", ".gnupg", ".claude", ".codex", ".ollama", ".config",
    "Library/Keychains", "Library/Mail", "Library/Messages", "Library/CloudStorage", "Library/Mobile Documents",
    "ReachNeoVault", "Pictures/Photos Library.photoslibrary",
];
/// Folder names that are protected wherever they are.
const PROTECTED_NAMES: &[&str] = &["Ai Projects", "ReachNeoVault", ".git"];
/// Containers whose children may be removed, never the container itself.
const CONTAINERS: &[&str] = &[
    "Library/Application Support", "Library/Caches", "Library/Containers", "Library/Group Containers",
    "Library/Logs", "Library/Preferences", "Library/Developer", "Library/LaunchAgents",
    "Library/HTTPStorages", "Library/Application Scripts", "Library/Saved Application State", "Library/WebKit",
];

/// Download caches whose git copies are made and managed by the tool itself, never by a person.
/// Only these exact folders skip the check for unsaved project work.
const TOOL_CACHES: &[&str] = &[".cargo/git", ".cache/uv", ".hermes/cache/uv"];

/// Folders in ~/Library where macOS and its own apps keep settings, accounts and databases.
const SYSTEM: &[&str] = &[
    "accounts", "appleaccount", "assistant", "autosave information", "biome", "calendars", "contacts", "cookies", "coredata",
    "corefollowup", "daemon containers", "donotdisturb", "duetexpertcenter", "favorites", "fonts", "homekit", "identityservices",
    "intelligenceplatform", "keyboard", "keyboardservices", "metadata", "passes", "personalizationportrait", "photos",
    "reminders", "safari", "sharing", "shortcuts", "sms", "spelling", "stickers", "suggestions", "trial", "weather",
];
/// Places in ~/Library where an entry named for Apple is macOS data, not something an app left.
const APPLE_KEEPS: &[&str] = &["application support", "containers", "group containers", "preferences", "launchagents", "application scripts", "webkit", "httpstorages"];

/// Whether `low`, a lower-case path below home, is macOS's own data. Temporary files and caches inside may go.
fn system_data(low: &str) -> bool {
    let parts: Vec<&str> = low.split('/').collect();
    let ["library", place, rest @ ..] = &parts[..] else { return false };
    if SYSTEM.contains(place) {
        return true;
    }
    let Some(name) = rest.first() else { return false };
    // Xcode and its tools are ordinary apps that people do remove.
    let apple = (name.starts_with("com.apple.") && !name.starts_with("com.apple.dt.")) || name.starts_with("group.com.apple.") || name.contains(".com.apple.")
        || matches!(*name, "addressbook" | "callhistorydb" | "clouddocs" | "knowledge" | "icloud" | "mobilesync" | "fileprovider" | "byhost" | ".globalpreferences.plist");
    let temporary = *place == "containers" && matches!(rest[1..], ["data", "tmp", _, ..] | ["data", "library", "caches", _, ..]);
    APPLE_KEEPS.contains(place) && apple && !temporary
}

/// Whether a path is somewhere macOS and developer tools expect to lose files: a cache, a log or a temporary folder.
/// Only these can be called safe. Anything else has to be looked at first.
pub fn disposable(path: &Path, home: &Path) -> bool {
    let Ok(rest) = path.strip_prefix(home) else { return false };
    let low = rest.to_string_lossy().to_lowercase();
    const INSIDE: &[&str] = &[
        "library/caches/", "library/logs/", ".cache/uv", ".cache/puppeteer/", ".cache/yt-dlp/", ".cache/youtube-dl/", ".npm/_cacache", ".npm/_logs/", ".npm/_npx", ".npm/_prebuilds/", ".android/cache/",
        ".dartserver/.analysis-driver/", ".bun/install/cache", ".hermes/cache/", ".omlx/cache",
    ];
    const NAMED: &[&str] = &["__pycache__", "gpucache", "graphitedawncache", "dawngraphitecache", "dawnwebgpucache", "component_crx_cache", "code cache", "shadercache", "grshadercache"];
    INSIDE.iter().any(|i| low.starts_with(i) && low.len() >= i.len())
        || low.split('/').any(|n| NAMED.contains(&n))
        || matches!(low.split('/').collect::<Vec<_>>()[..], ["library", "containers", _, "data", "tmp", _, ..] | ["library", "containers", _, "data", "library", "caches" | "logs", _, ..])
}

/// Why a path must stay, or `None` when it may go to the Trash.
/// `never` holds the user's own "never clean" folders as absolute paths.
pub fn refusal(path: &Path, home: &Path, never: &[PathBuf]) -> Option<&'static str> {
    if !path.is_absolute() || path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Some("not a plain path");
    }
    let names: Vec<String> = path.components().filter_map(|c| match c {
        Component::Normal(n) => Some(n.to_string_lossy().to_lowercase()),
        _ => None,
    }).collect();
    if PROTECTED_NAMES.iter().any(|p| names.iter().any(|n| n == &p.to_lowercase())) {
        return Some("protected folder");
    }
    // The volume ignores letter case, so the comparison does too.
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let target = low(path);
    let kept = PROTECTED.iter().map(|p| home.join(p)).chain(never.iter().cloned());
    for p in kept {
        let p = low(&p);
        if target.starts_with(&p) || p.starts_with(&target) {
            return Some("protected folder");
        }
    }
    if let Ok(rest) = target.strip_prefix(low(home)) {
        // Home itself, ~/Documents, ~/Library and the like.
        // Any other folder there, such as one an app made, may go when it was picked by name.
        let first = rest.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
        if rest.components().count() < 2 && (first.is_empty() || first.starts_with('.') || crate::trace::home_folder(&first)) {
            return Some("a main folder");
        }
        if CONTAINERS.iter().any(|c| rest == Path::new(&c.to_lowercase())) {
            return Some("a main folder");
        }
        if system_data(&rest.to_string_lossy()) {
            return Some("macOS uses it");
        }
        return None;
    }
    let apps = Path::new("/applications");
    if target.starts_with(apps) && target.extension().is_some_and(|e| e == "app") {
        return None;
    }
    Some("outside your home folder")
}

/// The same check, after following links in the parent so a shortcut cannot lead somewhere else.
pub fn check(path: &Path, home: &Path, never: &[PathBuf]) -> Result<(), String> {
    let real = place(path, home, never, refusal)?;
    let tools = home.canonicalize().is_ok_and(|h| TOOL_CACHES.iter().any(|c| real == h.join(c)));
    if !tools && holds_unsaved_work(&real, home) {
        return Err("holds project work that is not committed and pushed".into());
    }
    Ok(())
}

/// For files traced to an app being uninstalled. Some places closed to every other screen open up:
/// the app's own hidden folder in home, its folder in ~/.config, and skills it marked as its own.
/// Project copies inside do not block it; the screen names them and leaves the item unticked.
pub fn check_traced(path: &Path, home: &Path, never: &[PathBuf]) -> Result<(), String> {
    place(path, home, never, traced_refusal).map(drop)
}

fn traced_refusal(path: &Path, home: &Path, never: &[PathBuf]) -> Option<&'static str> {
    let why = refusal(path, home, never)?;
    let Ok(rest) = path.strip_prefix(home) else { return Some(why) };
    let parts: Vec<String> = rest.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let open = match parts[..] {
        [one] => one.starts_with('.') && !crate::trace::home_folder(one) && !PROTECTED.contains(&one),
        [".config", _] => true,
        [_, "skills", _] => crate::trace::managed_by(path).is_some(),
        _ => false,
    };
    // The person's own "never clean" list always wins.
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let listed = never.iter().any(|n| low(path).starts_with(low(n)) || low(n).starts_with(low(path)));
    if open && !listed { None } else { Some(why) }
}

/// Where Finder keeps iPhone and iPad backups, below home.
pub const BACKUPS: &str = "Library/Application Support/MobileSync/Backup";

/// Whether a path lies inside something protected, or is it. Folders that only contain such a thing are not.
pub fn kept(path: &Path, home: &Path, never: &[PathBuf]) -> bool {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let target = low(path);
    PROTECTED.iter().map(|p| home.join(p)).chain(never.iter().cloned()).any(|p| target.starts_with(low(&p)))
        || path.components().any(|c| PROTECTED_NAMES.iter().any(|p| c.as_os_str().to_string_lossy().eq_ignore_ascii_case(p)))
}

/// One whole device backup, picked by the person. Nothing else among macOS's own data opens up.
pub fn check_backup(path: &Path, home: &Path, never: &[PathBuf]) -> Result<(), String> {
    let plain = !path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir));
    if !plain || path.parent() != Some(home.join(BACKUPS).as_path()) || path.file_name().is_none() {
        return Err("not a device backup".into());
    }
    if kept(path, home, never) || never.iter().any(|n| n.starts_with(path)) {
        return Err("protected folder".into());
    }
    let kind = path.symlink_metadata().map_err(|_| "no longer there".to_string())?;
    if kind.is_dir() && path.join("Info.plist").is_file() { Ok(()) } else { Err("not a device backup".into()) }
}

type Rule = fn(&Path, &Path, &[PathBuf]) -> Option<&'static str>;

/// Applies `rule` to the path as given and as it really is, and returns the real one.
fn place(path: &Path, home: &Path, never: &[PathBuf], rule: Rule) -> Result<PathBuf, String> {
    if let Some(why) = rule(path, home, never) {
        return Err(why.into());
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return Err("not a plain path".into()) };
    let real = parent.canonicalize().map_err(|_| "no longer there".to_string())?.join(name);
    if let Some(why) = rule(&real, home, never) {
        return Err(why.into());
    }
    path.symlink_metadata().map_err(|_| "no longer there".to_string())?;
    Ok(real)
}

/// Project copies inside `path` with changes or commits that exist nowhere else.
pub fn unsaved_within(path: &Path) -> Vec<PathBuf> {
    repos_within(path, 4).into_iter().filter(|r| unsaved(r)).collect()
}

/// Whether removing `path` would lose git work. Files a project ignores (build folders and
/// the like) may go; anything else in a project with changes or unpushed commits stays.
fn holds_unsaved_work(path: &Path, home: &Path) -> bool {
    let home = home.canonicalize().unwrap_or_else(|_| home.to_path_buf());
    // The project around the item. Home itself is skipped: a dotfiles repo would hold everything.
    let around = path.ancestors().skip(1).take_while(|d| *d != home).find(|d| d.join(".git").exists());
    if let Some(repo) = around {
        if git(repo, &["check-ignore", "-q", "--", &path.to_string_lossy()]).is_none() && unsaved(repo) {
            return true;
        }
    }
    // Projects the item is, or contains.
    repos_within(path, 4).iter().any(|repo| unsaved(repo))
}

fn repos_within(dir: &Path, depth: u8) -> Vec<PathBuf> {
    if !dir.symlink_metadata().is_ok_and(|m| m.is_dir()) {
        return Vec::new();
    }
    if dir.join(".git").exists() {
        return vec![dir.to_path_buf()];
    }
    let Ok(entries) = std::fs::read_dir(dir) else { return Vec::new() };
    if depth == 0 {
        return Vec::new();
    }
    entries.flatten().flat_map(|e| repos_within(&e.path(), depth - 1)).collect()
}

/// Changes, stashes or commits no remote has. A project git cannot read counts as unsaved.
fn unsaved(repo: &Path) -> bool {
    let changes = git(repo, &["status", "--porcelain"]);
    let local = git(repo, &["rev-list", "-n", "1", "--all", "--not", "--remotes"]);
    !matches!((changes, local), (Some(a), Some(b)) if a.is_empty() && b.is_empty())
}

/// Output of a read-only git command, or `None` when it did not succeed.
fn git(repo: &Path, args: &[&str]) -> Option<String> {
    let out = std::process::Command::new("/usr/bin/git")
        .args(["--no-optional-locks", "-c", "core.fsmonitor=false", "-C"])
        .arg(repo)
        .args(args)
        .stdin(std::process::Stdio::null())
        .output()
        .ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).trim().to_string())
}

/// Moves one item to the Trash and returns where it landed.
pub fn trash(path: &Path) -> Result<PathBuf, String> {
    use objc2_foundation::{NSFileManager, NSString, NSURL};
    let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
    let mut landed = None;
    NSFileManager::defaultManager()
        .trashItemAtURL_resultingItemURL_error(&url, Some(&mut landed))
        .map_err(|e| e.localizedDescription().to_string())?;
    landed.and_then(|u| u.path()).map(|p| PathBuf::from(p.to_string())).ok_or_else(|| "moved, but macOS did not say where".into())
}

/// Whether `path` is one thing lying directly in this person's Trash, and not the Trash itself.
fn in_trash(path: &Path, home: &Path) -> bool {
    let bin = home.join(".Trash");
    path.parent() == Some(bin.as_path())
        && path.file_name().is_some_and(|n| n != ".DS_Store")
        && !path.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir))
        // A Trash that is really a link to somewhere else is left alone.
        && bin.symlink_metadata().is_ok_and(|m| m.is_dir())
}

/// Deletes one thing in the Trash for good. The only permanent delete in Cleanflow; links are removed, never followed.
pub fn erase(path: &Path, home: &Path) -> Result<(), String> {
    if !in_trash(path, home) {
        return Err("not in the Trash".into());
    }
    let kind = path.symlink_metadata().map_err(|_| "no longer there".to_string())?;
    if kind.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) }.map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keeps_what_matters() {
        let home = Path::new("/Users/a");
        let mine = [PathBuf::from("/Users/a/work/keep")];
        for bad in [
            "/Users/a", "/Users/a/Documents", "/Users/a/Library/Caches", "/Users/a/.ssh/id", "/Users/a/.claude",
            "/Users/a/x/Ai Projects/app/target", "/Users/a/code/app/.git", "/Users/a/Library/CloudStorage/s/node_modules",
            "/Users/a/work", "/Users/a/work/keep/build", "/Users/a/Library/Caches/../../.ssh", "/System/Library",
            "/Applications", "/usr/local/bin", "relative/path", "/Users/b/Downloads/x.dmg",
        ] {
            assert!(refusal(Path::new(bad), home, &mine).is_some(), "{bad} should be kept");
        }
        for ok in ["/Users/a/pinokio", "/Users/a/Library/Caches/thing", "/Users/a/Downloads/x.dmg", "/Users/a/code/app/node_modules", "/Applications/Zoom.app"] {
            assert_eq!(refusal(Path::new(ok), home, &mine), None, "{ok}");
        }
    }

    #[test]
    fn what_macos_needs_always_stays() {
        let home = Path::new("/Users/a");
        for bad in ["Preferences/com.apple.dock.plist", "Preferences/.GlobalPreferences.plist", "Preferences/ByHost/x.plist", "Application Support/com.apple.TCC", "Application Support/com.apple.TCC/TCC.db",
                    "Application Support/AddressBook", "Application Support/MobileSync/Backup/x", "Containers/com.apple.Notes", "Containers/com.apple.Notes/Data/Library/Notes/n",
                    "Containers/com.apple.Safari/Data/tmp", "Group Containers/group.com.apple.notes", "Group Containers/ABC.com.apple.x", "Calendars/x", "Accounts/Accounts4.sqlite",
                    "Cookies/x", "Safari/Bookmarks.plist", "Fonts/mine.ttf", "Photos/x", "LaunchAgents/com.apple.x.plist"] {
            let p = home.join("Library").join(bad);
            assert!(refusal(&p, home, &[]).is_some(), "{bad} must stay");
            assert!(traced_refusal(&p, home, &[]).is_some(), "{bad} must stay in an uninstall");
        }
        for bad in ["/System/Library/x", "/Library/Apple/x", "/private/var/db/x", "/usr/bin/x", "/Library/Extensions/x.kext", "/Applications/A.app/Contents/x"] {
            assert!(refusal(Path::new(bad), home, &[]).is_some(), "{bad} must stay");
        }
        for ok in ["Containers/com.apple.geod/Data/tmp/x", "Containers/com.apple.x/Data/Library/Caches/y", "Caches/com.apple.helpd/x", "Preferences/com.zoom.plist", "Application Support/Pinokio"] {
            assert_eq!(refusal(&home.join("Library").join(ok), home, &[]), None, "{ok}");
        }
    }

    #[test]
    fn only_known_throwaway_places_count_as_safe() {
        let home = Path::new("/Users/a");
        for no in ["Library/Preferences/com.zoom.plist", "Library/Application Support/Figma/data", "Documents/x", "code/app/src", "Library/Containers/com.zoom/Data/Documents/x",
                   "Library/Caches", ".cachet/x", ".npm/other", "Library/Containers/com.zoom/Data/tmp", ".cache/codex-runtimes/x", ".cache/huggingface/hub", ".cache/opencode/bin"] {
            assert!(!disposable(&home.join(no), home), "{no}");
        }
        assert!(!disposable(Path::new("/Library/Caches/x"), home));
        for yes in ["Library/Caches/x", "Library/Logs/x", ".npm/_cacache", "Applio/rvc/__pycache__", "Library/Containers/com.zoom/Data/tmp/x", ".dartServer/.analysis-driver/a"] {
            assert!(disposable(&home.join(yes), home), "{yes}");
        }
    }

    #[test]
    fn an_uninstall_reaches_only_the_apps_own_places() {
        let home = std::env::temp_dir().canonicalize().unwrap().join(format!("cf-traced-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        for rel in [".pinokio/x", "pinokio/x", ".config/pinokio/x", ".claude/skills/gepeto/SKILL.md", ".claude/skills/mine/SKILL.md",
                    ".claude/history", ".ssh/id", ".local/x", ".docker/x", "Documents/x", "Library/Mail/x", "ReachNeoVault/x"] {
            let p = home.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "x").unwrap();
        }
        std::fs::write(home.join(".claude/skills/gepeto/.pinokio-managed.json"), r#"{"manager":"pinokio"}"#).unwrap();
        let ok = |rel: &str| check_traced(&home.join(rel), &home, &[]).is_ok();
        for rel in [".pinokio", "pinokio", ".config/pinokio", ".claude/skills/gepeto"] {
            assert!(ok(rel), "{rel} may go");
            assert!(check_traced(&home.join(rel), &home, &[home.join(rel)]).is_err(), "{rel} is on the never list");
        }
        assert!(check(&home.join(".pinokio"), &home, &[]).is_err());
        for rel in [".claude", ".claude/skills", ".claude/skills/mine", ".claude/history", ".ssh", ".ssh/id", ".config", ".local", ".docker",
                    "Documents", "Library", "Library/Mail", "ReachNeoVault"] {
            assert!(!ok(rel), "{rel} must stay");
        }
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_tools_own_git_copies_do_not_hold_its_cache() {
        let home = std::env::temp_dir().canonicalize().unwrap().join(format!("cf-cache-{}", std::process::id()));
        for rel in [".cache/uv", ".cache/mine", ".cache/uv/git"] {
            let repo = home.join(rel).join("copy");
            std::fs::create_dir_all(&repo).unwrap();
            assert!(git(&repo, &["init", "-q"]).is_some());
            std::fs::write(repo.join("new"), "x").unwrap();
        }
        assert!(check(&home.join(".cache/uv"), &home, &[]).is_ok());
        assert!(check(&home.join(".cache/uv"), &home, &[home.join(".cache/uv")]).is_err(), "the never list wins");
        assert!(check(&home.join(".cache/uv/git"), &home, &[]).is_err());
        assert!(check(&home.join(".cache/mine"), &home, &[]).is_err());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_link_cannot_lead_into_a_protected_folder() {
        let home = std::env::temp_dir().canonicalize().unwrap().join(format!("cf-link-{}", std::process::id()));
        std::fs::create_dir_all(home.join(".ssh")).unwrap();
        std::fs::create_dir_all(home.join("stuff")).unwrap();
        std::fs::write(home.join(".ssh/id"), "x").unwrap();
        std::os::unix::fs::symlink(home.join(".ssh"), home.join("stuff/link")).unwrap();
        assert!(check(&home.join("stuff/link/id"), &home, &[]).is_err());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn trash_returns_the_file_to_be_put_back() {
        let file = std::env::temp_dir().join(format!("cf-trash-test-{}", std::process::id()));
        std::fs::write(&file, "x").unwrap();
        let landed = trash(&file).unwrap();
        assert!(!file.exists() && landed.exists());
        std::fs::rename(&landed, &file).unwrap();
        std::fs::remove_file(&file).unwrap();
    }

    /// A throwaway home folder holding everything that must survive, and things that may go.
    #[test]
    fn a_fake_home_keeps_what_matters() {
        let home = std::env::temp_dir().canonicalize().unwrap().join(format!("cf-home-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        let put = |rel: &str| {
            let p = home.join(rel);
            std::fs::create_dir_all(p.parent().unwrap()).unwrap();
            std::fs::write(&p, "x").unwrap();
        };
        let run = |dir: &str, args: &[&str]| {
            let ok = std::process::Command::new("/usr/bin/git")
                .args(["-c", "user.name=t", "-c", "user.email=t@t", "-c", "commit.gpgsign=false", "-c", "core.hooksPath=/dev/null", "-C"])
                .arg(home.join(dir)).args(args).output().unwrap().status.success();
            assert!(ok, "git {args:?} in {dir}");
        };
        let project = |dir: &str| {
            put(&format!("{dir}/main.rs"));
            std::fs::write(home.join(dir).join(".gitignore"), "node_modules/\n").unwrap();
            put(&format!("{dir}/node_modules/a/index.js"));
            run(dir, &["init", "-q"]);
            run(dir, &["add", "."]);
            run(dir, &["commit", "-qm", "one"]);
        };
        let pushed = |dir: &str| {
            project(dir);
            let bare = format!("{dir}.git-remote");
            std::fs::create_dir_all(home.join(&bare)).unwrap();
            run(&bare, &["init", "-q", "--bare"]);
            run(dir, &["remote", "add", "origin", home.join(&bare).to_str().unwrap()]);
            run(dir, &["push", "-q", "origin", "HEAD"]);
        };
        for rel in [".ssh/id", ".claude/history", ".ollama/models/m", "Library/Keychains/k", "Library/Mail/m",
                    "Library/Mobile Documents/d", "ReachNeoVault/note.md", "Desktop/Ai Projects/a/file",
                    "Pictures/Photos Library.photoslibrary/p", "Library/Caches/thing/blob", "Downloads/old.dmg"] {
            put(rel);
        }
        project("code/unpushed");
        pushed("code/done");
        pushed("code/edited");
        put("code/edited/new.txt");

        let ok = |rel: &str| check(&home.join(rel), &home, &[]).is_ok();
        for rel in [".ssh", ".ssh/id", ".claude/history", ".ollama/models", "Library/Keychains/k", "Library/Mail",
                    "Library/Mobile Documents/d", "ReachNeoVault/note.md", "Desktop/Ai Projects/a/file", "Desktop/Ai Projects",
                    "Pictures/Photos Library.photoslibrary", "Library/Caches", "Downloads", "code", "code/unpushed",
                    "code/unpushed/main.rs", "code/edited", "code/edited/new.txt", "code/edited/main.rs"] {
            assert!(!ok(rel), "{rel} must stay");
        }
        for rel in ["Library/Caches/thing", "Downloads/old.dmg", "code/unpushed/node_modules", "code/edited/node_modules",
                    "code/done", "code/done/main.rs"] {
            assert!(ok(rel), "{rel} may go");
        }
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn only_a_whole_device_backup_may_go() {
        let home = std::env::temp_dir().canonicalize().unwrap().join(format!("cf-backup-{}", std::process::id()));
        let at = home.join(BACKUPS).join("00008140-AA");
        std::fs::create_dir_all(at.join("0a")).unwrap();
        std::fs::create_dir_all(home.join(BACKUPS).join("other")).unwrap();
        std::fs::write(at.join("Info.plist"), "x").unwrap();
        assert!(check_backup(&at, &home, &[]).is_ok());
        assert!(check(&at, &home, &[]).is_err(), "every other screen keeps it");
        assert!(check_backup(&at, &home, std::slice::from_ref(&at)).is_err(), "the never list wins");
        for bad in ["", "other", "00008140-AA/0a", "00008140-AA/Info.plist", "..", "none"] {
            assert!(check_backup(&home.join(BACKUPS).join(bad), &home, &[]).is_err(), "{bad}");
        }
        assert!(check_backup(&home.join("Documents"), &home, &[]).is_err());
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn a_folder_is_not_kept_for_what_it_contains() {
        let home = Path::new("/Users/a");
        assert!(!kept(&home.join("Pictures"), home, &[]));
        assert!(kept(&home.join("pictures/photos library.photoslibrary/x"), home, &[]));
        assert!(kept(&home.join("x/ai projects/y"), home, &[]));
        assert!(kept(&home.join("Movies/Family/a.mov"), home, &[home.join("Movies/Family")]));
        assert!(!kept(&home.join("Movies"), home, &[home.join("Movies/Family")]));
    }

    /// Only the rule is tested here; nothing is deleted.
    #[test]
    fn only_things_lying_directly_in_the_trash_may_be_erased() {
        let home = std::env::temp_dir().join(format!("cf-bin-test-{}", std::process::id()));
        std::fs::create_dir_all(home.join(".Trash")).unwrap();
        for bad in [".Trash", ".Trash/old/deep", ".Trash/../Documents", ".Trash/..", "Documents", "Documents/letter", ".Trash/.DS_Store", ".Trashes/x", ""] {
            assert!(!in_trash(&home.join(bad), &home), "{bad}");
        }
        assert!(!in_trash(Path::new("/"), &home));
        assert!(!in_trash(Path::new(".Trash/old"), &home));
        assert!(in_trash(&home.join(".Trash/old"), &home));
        // A Trash that is a link leads somewhere else, and so does one that is missing.
        let other = home.join("linked");
        std::fs::create_dir_all(&other).unwrap();
        std::os::unix::fs::symlink(home.join(".Trash"), other.join(".Trash")).unwrap();
        assert!(!in_trash(&other.join(".Trash/old"), &other));
        assert!(!in_trash(&home.join("none/.Trash/old"), &home.join("none")));
    }
}
