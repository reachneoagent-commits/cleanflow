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
        if rest.components().count() < 2 {
            return Some("a main folder");
        }
        if CONTAINERS.iter().any(|c| rest == Path::new(&c.to_lowercase())) {
            return Some("a main folder");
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
    if let Some(why) = refusal(path, home, never) {
        return Err(why.into());
    }
    let (Some(parent), Some(name)) = (path.parent(), path.file_name()) else { return Err("not a plain path".into()) };
    let real = parent.canonicalize().map_err(|_| "no longer there".to_string())?.join(name);
    if let Some(why) = refusal(&real, home, never) {
        return Err(why.into());
    }
    path.symlink_metadata().map_err(|_| "no longer there".to_string())?;
    Ok(())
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
        for ok in ["/Users/a/Library/Caches/thing", "/Users/a/Downloads/x.dmg", "/Users/a/code/app/node_modules", "/Applications/Zoom.app"] {
            assert_eq!(refusal(Path::new(ok), home, &mine), None, "{ok}");
        }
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
}
