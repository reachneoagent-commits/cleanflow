//! The person's own files they may not need: large ones, downloads, exact copies and device backups.
//! It only looks. Hidden folders, ~/Library, projects, cloud folders and app libraries are never opened.

use std::collections::{HashMap, HashSet};
use std::fs::Metadata;
use std::io::Read;
use std::os::macos::fs::MetadataExt as _;
use std::os::unix::fs::MetadataExt as _;
use std::path::{Path, PathBuf};

use serde::Serialize;
use sha2::{Digest, Sha256};

use crate::{jobs, safety};

const LARGE: u64 = 1_000_000_000;
/// Smaller copies are not worth anyone's time.
const TWIN: u64 = 1_000_000;
/// Copies are only looked for where people keep their own things. Elsewhere a program may need both.
const OWN: &[&str] = &["Desktop", "Documents", "Downloads", "Movies", "Music", "Pictures", "Public"];
/// Folders in home that belong to a tool or are kept the same on other devices.
const SKIP: &[&str] = &[
    "library", "applications", "bin", "go", "pinokio", "node_modules", "synologydrive", "dropbox", "google drive", "my drive", "box", "box sync", "mega", "nextcloud",
    "pcloud drive", "icloud drive", "shared with me",
];
/// A folder holding one of these is a project or a tool's own folder.
const PROJECT: &[&str] = &[".git", "package.json", "Cargo.toml", "pyvenv.cfg", "conda-meta", "node_modules", "go.mod", ".hg", ".svn"];
/// Folders that Finder shows as one file.
const BUNDLES: &[(&str, &str)] = &[
    ("utm", "Virtual machine"), ("vmwarevm", "Virtual machine"), ("pvm", "Virtual machine"), ("logicx", "Music project"), ("band", "Music project"),
    ("fcpbundle", "Final Cut library"), ("imovielibrary", "iMovie library"), ("screenflow", "Video project"), ("key", "Document"), ("pages", "Document"), ("numbers", "Document"), ("rtfd", "Document"),
];
/// Libraries an app keeps in order itself. They are never listed or opened.
const LIBRARIES: &[&str] = &["app", "photoslibrary", "aplibrary", "migratedphotolibrary", "musiclibrary", "tvlibrary", "lrdata", "lrcat-data", "sparsebundle", "backupbundle", "framework", "plugin", "component", "bundle", "xcodeproj", "xcworkspace", "playground"];
/// A download that is still running.
const RUNNING: &[&str] = &["crdownload", "download", "part", "partial", "opdownload", "aria2"];

#[derive(Serialize, Clone, Debug)]
pub struct Row {
    pub path: String,
    name: String,
    /// The folder it is in, starting with ~ inside home.
    folder: String,
    pub size: u64,
    kind: &'static str,
    /// The last sign of use: opened, changed or added, and when, in seconds since 1970.
    word: &'static str,
    at: i64,
    /// The newest backup of its device.
    newest: bool,
}

#[derive(Serialize, Default)]
pub struct Shown {
    large: Vec<Row>,
    downloads: Vec<Row>,
    twins: Vec<Vec<Row>>,
    phones: Vec<Row>,
    /// Folders macOS did not let Cleanflow into.
    closed: Vec<String>,
    phones_closed: bool,
}

impl Shown {
    pub fn paths(&self) -> HashSet<PathBuf> {
        self.large.iter().chain(&self.downloads).chain(self.twins.iter().flatten()).chain(&self.phones).map(|r| PathBuf::from(&r.path)).collect()
    }
}

/// One of several exact copies, as it was when they were compared.
#[derive(Clone, PartialEq, Debug)]
pub struct Copy {
    path: PathBuf,
    len: u64,
    changed: (i64, i64),
}

impl Copy {
    fn still(&self) -> bool {
        self.path.symlink_metadata().is_ok_and(|m| m.is_file() && m.len() == self.len && (m.mtime(), m.mtime_nsec()) == self.changed)
    }
}

#[derive(Clone)]
struct File {
    path: PathBuf,
    meta: Metadata,
    own: bool,
}

#[derive(Default)]
struct Walk {
    files: Vec<File>,
    bundles: Vec<(PathBuf, &'static str, Metadata)>,
    closed: Vec<String>,
}

fn ext(path: &Path) -> String {
    path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default()
}

/// Only a placeholder is on this Mac; the file itself is in the cloud. Opening it would download it.
fn in_cloud(meta: &Metadata) -> bool {
    const DATALESS: u32 = 0x4000_0000;
    meta.st_flags() & DATALESS != 0
}

fn walk(dir: &Path, home: &Path, never: &[PathBuf], own: bool, depth: u8, out: &mut Walk, tell: &dyn Fn(&str)) {
    if jobs::stopped() || depth == 0 {
        return;
    }
    let entries = match std::fs::read_dir(dir) {
        Ok(e) => e,
        Err(e) => {
            if e.kind() == std::io::ErrorKind::PermissionDenied {
                out.closed.push(crate::tools::short(&dir.to_string_lossy(), home));
            }
            return;
        }
    };
    let entries: Vec<_> = entries.flatten().collect();
    if dir != home && entries.iter().any(|e| PROJECT.contains(&&*e.file_name().to_string_lossy())) {
        return;
    }
    tell(&dir.to_string_lossy());
    for e in entries {
        let name = e.file_name().to_string_lossy().to_lowercase();
        let path = e.path();
        // The entry's own details; a link is not followed.
        let Ok(meta) = e.metadata() else { continue };
        if name.starts_with('.') || meta.is_symlink() || in_cloud(&meta) || safety::kept(&path, home, never) {
            continue;
        }
        if meta.is_file() {
            if meta.len() >= TWIN {
                out.files.push(File { path, meta, own });
            }
        } else if meta.is_dir() {
            let kind = ext(&path);
            if LIBRARIES.contains(&kind.as_str()) || (dir == home && (SKIP.contains(&name.as_str()) || name.starts_with("onedrive"))) {
                continue;
            }
            if let Some((_, what)) = BUNDLES.iter().find(|(b, _)| *b == kind) {
                out.bundles.push((path, what, meta));
                continue;
            }
            // Music and TV keep these folders in order themselves.
            let kept = matches!(&*crate::tools::short(&path.to_string_lossy(), home).to_lowercase(), "~/music/music" | "~/music/itunes" | "~/movies/tv");
            let mine = if dir == home { OWN.iter().any(|o| o.to_lowercase() == name) } else { own && !kept };
            walk(&path, home, never, mine, depth - 1, out, tell);
        }
    }
}

fn kind_of(path: &Path, dir: bool) -> &'static str {
    let e = ext(path);
    if let Some((_, what)) = BUNDLES.iter().find(|(b, _)| *b == e) {
        return what;
    }
    match e.as_str() {
        "app" => "App",
        _ if dir => "Folder",
        "mov" | "mp4" | "mkv" | "m4v" | "avi" | "webm" | "mts" | "mxf" => "Video",
        "jpg" | "jpeg" | "png" | "heic" | "tif" | "tiff" | "gif" | "webp" | "dng" | "nef" | "cr2" | "cr3" | "arw" | "psd" => "Picture",
        "mp3" | "m4a" | "wav" | "aif" | "aiff" | "flac" | "aac" | "ogg" => "Audio",
        "dmg" | "iso" | "img" | "sparseimage" => "Disk image",
        "pkg" | "mpkg" | "xip" | "ipa" | "apk" | "exe" | "msi" => "Installer",
        "zip" | "rar" | "7z" | "tar" | "gz" | "tgz" | "xz" | "bz2" | "zst" => "Archive",
        "vmdk" | "vdi" | "qcow2" | "vhdx" => "Virtual machine",
        "safetensors" | "gguf" | "ggml" | "ckpt" | "pt" | "pth" | "onnx" => "AI model",
        "pdf" | "doc" | "docx" | "txt" | "md" | "rtf" | "xls" | "xlsx" | "csv" | "ppt" | "pptx" | "key" | "pages" | "numbers" | "epub" => "Document",
        _ => "File",
    }
}

/// "2026-12-21 14:09:31 +0000" as seconds since 1970.
fn seconds(text: &str) -> Option<i64> {
    let n: Vec<i64> = text.split([' ', '-', ':', '+']).filter(|p| !p.is_empty()).take(6).map(|p| p.parse().ok()).collect::<Option<_>>()?;
    let [y, m, d, h, min, s] = n[..] else { return None };
    // Days from the calendar date, by Howard Hinnant's method.
    let y = if m <= 2 { y - 1 } else { y };
    let (era, yoe) = (y.div_euclid(400), y.rem_euclid(400));
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * 86_400 + h * 3600 + min * 60 + s)
}

/// When each was added and last opened, as Spotlight knows it.
fn read_dates(text: &str, wanted: usize) -> Vec<(Option<i64>, Option<i64>)> {
    let mut all = Vec::new();
    for line in text.lines() {
        let Some((key, value)) = line.split_once('=') else { continue };
        match key.trim() {
            "kMDItemDateAdded" => all.push((seconds(value.trim()), None)),
            "kMDItemLastUsedDate" => if let Some(last) = all.last_mut() { last.1 = seconds(value.trim()) },
            _ => {}
        }
    }
    // A file that went away in between shifts the rest, so then none is trusted.
    if all.len() == wanted { all } else { vec![(None, None); wanted] }
}

pub fn dates(paths: &[PathBuf]) -> Vec<(Option<i64>, Option<i64>)> {
    paths.chunks(200).flat_map(|some| {
        let mut c = std::process::Command::new("/usr/bin/mdls");
        c.args(["-name", "kMDItemDateAdded", "-name", "kMDItemLastUsedDate"]).args(some);
        let text = jobs::output(&mut c).map(|o| String::from_utf8_lossy(&o.stdout).into_owned()).unwrap_or_default();
        read_dates(&text, some.len())
    }).collect()
}

fn row(path: &Path, home: &Path, size: u64, kind: &'static str) -> Row {
    let folder = path.parent().map(|p| crate::tools::short(&p.to_string_lossy(), home)).unwrap_or_default();
    Row {
        path: path.to_string_lossy().into_owned(),
        name: path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(),
        folder: if folder == "~/" { "~".into() } else { folder },
        size, kind, word: "Changed", at: 0, newest: false,
    }
}

/// Notes the latest sign of use on each row.
fn date(rows: &mut [Row]) {
    let paths: Vec<PathBuf> = rows.iter().map(|r| PathBuf::from(&r.path)).collect();
    for (r, (added, used)) in rows.iter_mut().zip(dates(&paths)) {
        let meta = Path::new(&r.path).symlink_metadata().ok();
        let signs = [("Changed", meta.as_ref().map(|m| m.mtime())), ("Added", added.or(meta.map(|m| m.st_birthtime()))), ("Opened", used)];
        if let Some((word, at)) = signs.into_iter().filter_map(|(w, t)| Some((w, t?))).max_by_key(|(_, t)| *t) {
            (r.word, r.at) = (word, at);
        }
    }
}

fn hash(path: &Path, limit: Option<u64>) -> Option<[u8; 32]> {
    let mut file = std::fs::File::open(path).ok()?.take(limit.unwrap_or(u64::MAX));
    let (mut sum, mut part) = (Sha256::new(), vec![0u8; 1 << 20]);
    loop {
        if jobs::stopped() {
            return None;
        }
        match file.read(&mut part).ok()? {
            0 => return Some(sum.finalize().into()),
            n => sum.update(&part[..n]),
        }
    }
}

fn split(files: Vec<File>, limit: Option<u64>, tell: &dyn Fn(&str)) -> Vec<Vec<File>> {
    let mut same: HashMap<[u8; 32], Vec<File>> = HashMap::new();
    for f in files {
        tell(&f.path.to_string_lossy());
        if let Some(sum) = hash(&f.path, limit) {
            same.entry(sum).or_default().push(f);
        }
    }
    same.into_values().filter(|g| g.len() > 1).collect()
}

/// Groups of files that are the same inside, best place first: the one to keep.
fn twins(files: &[File], home: &Path, tell: &dyn Fn(&str)) -> Vec<Vec<File>> {
    let mut sizes: HashMap<u64, Vec<File>> = HashMap::new();
    let mut had = HashSet::new();
    for f in files.iter().filter(|f| f.own) {
        // Two names for one file share the same space, so removing one frees nothing.
        if had.insert((f.meta.dev(), f.meta.ino())) {
            sizes.entry(f.meta.len()).or_default().push(f.clone());
        }
    }
    let mut groups: Vec<Vec<File>> = sizes.into_values().filter(|g| g.len() > 1)
        .flat_map(|g| split(g, Some(65_536), tell)).flat_map(|g| split(g, None, tell)).collect();
    let passing = |f: &File| f.path.starts_with(home.join("Downloads")) || f.path.starts_with(home.join("Desktop"));
    for g in &mut groups {
        g.sort_by_key(|f| (passing(f), f.meta.mtime(), f.path.clone()));
    }
    groups.sort_by_key(|g| std::cmp::Reverse(g[0].meta.len() * (g.len() as u64 - 1)));
    groups
}

/// iPhone and iPad backups, and whether macOS kept Cleanflow out.
fn phones(home: &Path) -> (Vec<Row>, bool) {
    let dir = home.join(safety::BACKUPS);
    let entries = match std::fs::read_dir(&dir) {
        Ok(e) => e,
        Err(e) => return (Vec::new(), e.kind() == std::io::ErrorKind::PermissionDenied),
    };
    let mut found: Vec<(String, Row)> = entries.flatten().filter_map(|e| {
        let info = plist::Value::from_file(e.path().join("Info.plist")).ok()?;
        let info = info.as_dictionary()?;
        let text = |k: &str| info.get(k).and_then(|v| v.as_string()).map(str::to_string);
        let at = info.get("Last Backup Date").and_then(|v| v.as_date()).and_then(|d| {
            std::time::SystemTime::from(d).duration_since(std::time::UNIX_EPOCH).ok()
        }).map_or(0, |d| d.as_secs() as i64);
        let device = text("Unique Identifier").or_else(|| text("Serial Number")).unwrap_or_else(|| e.file_name().to_string_lossy().into_owned());
        let mut r = row(&e.path(), home, crate::tools::size_of(&e.path()), "Device backup");
        r.name = text("Device Name").or_else(|| text("Display Name")).unwrap_or_else(|| "Unknown device".into());
        r.folder = text("Product Name").unwrap_or_default();
        (r.word, r.at) = ("Backed up", at);
        Some((device.to_lowercase(), r))
    }).collect();
    found.sort_by_key(|(_, r)| std::cmp::Reverse(r.at));
    let mut had = HashSet::new();
    (found.into_iter().map(|(device, mut r)| { r.newest = had.insert(device); r }).collect(), false)
}

/// Everything at once. `installers` are installer files the engine knows, wherever they are.
pub fn find(home: &Path, never: &[PathBuf], installers: Vec<PathBuf>, step: &dyn Fn(&str, &str)) -> (Shown, Vec<Vec<Copy>>) {
    let may = |p: &Path| safety::check(p, home, never).is_ok();
    let mut out = Walk::default();
    walk(home, home, never, false, 14, &mut out, &|at| step("Looking through your folders", at));

    let mut large: Vec<Row> = out.files.iter().filter(|f| f.meta.len() >= LARGE && may(&f.path)).map(|f| row(&f.path, home, f.meta.blocks() * 512, kind_of(&f.path, false))).collect();
    for (path, kind, _) in &out.bundles {
        step("Measuring", &path.to_string_lossy());
        let size = crate::tools::size_of(path);
        if size >= LARGE && may(path) {
            large.push(row(path, home, size, kind));
        }
    }

    let downloads = home.join("Downloads");
    let direct: Vec<PathBuf> = std::fs::read_dir(&downloads).into_iter().flatten().flatten().filter(|e| {
        let name = e.file_name().to_string_lossy().to_string();
        // macOS marks its own "Icon" file with a line end.
        !name.starts_with('.') && !name.ends_with('\r') && !RUNNING.contains(&ext(&e.path()).as_str()) && e.metadata().is_ok_and(|m| !m.is_symlink() && !in_cloud(&m))
    }).map(|e| e.path()).collect();
    let others = installers.into_iter().filter(|p| !p.starts_with(&downloads));
    let mut down: Vec<Row> = direct.into_iter().chain(others).filter(|p| !jobs::stopped() && may(p)).map(|p| {
        step("Measuring downloads", &p.to_string_lossy());
        row(&p, home, crate::tools::size_of(&p), kind_of(&p, p.is_dir()))
    }).collect();

    let groups = twins(&out.files, home, &|at| step("Comparing files that are the same size", at));
    let groups: Vec<Vec<File>> = groups.into_iter().map(|g| g.into_iter().filter(|f| may(&f.path)).collect::<Vec<_>>()).filter(|g| g.len() > 1).collect();
    let copies = groups.iter().map(|g| g.iter().map(|f| Copy { path: f.path.clone(), len: f.meta.len(), changed: (f.meta.mtime(), f.meta.mtime_nsec()) }).collect()).collect();
    let twins = groups.iter().map(|g| g.iter().map(|f| Row { at: f.meta.mtime(), ..row(&f.path, home, f.meta.blocks() * 512, kind_of(&f.path, false)) }).collect()).collect();

    step("Looking for device backups", "");
    let (phones, phones_closed) = phones(home);
    let phones = phones.into_iter().filter(|r| safety::check_backup(Path::new(&r.path), home, never).is_ok()).collect();

    step("Reading when things were opened", "");
    date(&mut large);
    date(&mut down);
    large.sort_by_key(|r| std::cmp::Reverse(r.size));
    down.sort_by_key(|r| std::cmp::Reverse(r.size));
    (Shown { large, downloads: down, twins, phones, closed: out.closed, phones_closed }, copies)
}

/// Copies that must stay, because nothing the same would be left after `going` moves.
/// A copy that changed since it was compared no longer counts as one.
pub fn last_copies(groups: &[Vec<Copy>], going: &HashSet<PathBuf>) -> HashSet<PathBuf> {
    let leaves = |c: &Copy| c.path.ancestors().any(|a| going.contains(a));
    groups.iter().filter(|g| g.iter().any(leaves) && !g.iter().any(|c| !leaves(c) && c.still()))
        .flat_map(|g| g.iter().filter(|c| going.contains(&c.path)).map(|c| c.path.clone())).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn home(name: &str) -> PathBuf {
        let home = std::env::temp_dir().canonicalize().unwrap().join(format!("cf-{name}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&home);
        std::fs::create_dir_all(&home).unwrap();
        home
    }
    fn put(home: &Path, rel: &str, fill: u8) {
        let p = home.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, vec![fill; 1_200_000]).unwrap();
    }

    #[test]
    fn finds_exact_copies_only_among_the_persons_own_files() {
        let home = home("twins");
        for rel in ["Downloads/a.mov", "Movies/film.mov", "Desktop/x/b.mov", "Documents/app/copy.mov", "Library/copy.mov", ".hidden/copy.mov", "Other/copy.mov",
                    "Pictures/Photos Library.photoslibrary/copy.mov", "Documents/kept/copy.mov", "Documents/Tool.app/copy.mov", "Music/Music/copy.mov"] {
            put(&home, rel, 1);
        }
        std::fs::write(home.join("Documents/app/package.json"), "{}").unwrap();
        put(&home, "Movies/other.mov", 2);
        std::fs::hard_link(home.join("Movies/film.mov"), home.join("Movies/same file.mov")).unwrap();
        std::os::unix::fs::symlink(home.join("Movies/film.mov"), home.join("Desktop/link.mov")).unwrap();
        // The same start and size, but a different end.
        let mut late = vec![1u8; 1_200_000];
        late[1_199_999] = 9;
        std::fs::write(home.join("Movies/late.mov"), late).unwrap();
        let (shown, copies) = find(&home, &[home.join("Documents/kept")], Vec::new(), &|_, _| {});
        assert_eq!(copies.len(), 1);
        let paths: Vec<_> = copies[0].iter().map(|c| c.path.strip_prefix(&home).unwrap().to_string_lossy().into_owned()).collect();
        assert_eq!(paths.len(), 3, "{paths:?}");
        assert!(paths[0].starts_with("Movies/"), "the one outside Downloads and Desktop is first: {paths:?}");
        assert!(shown.large.is_empty());
        assert_eq!(shown.downloads.len(), 1);

        let all: HashSet<PathBuf> = copies[0].iter().map(|c| c.path.clone()).collect();
        assert_eq!(last_copies(&copies, &all), all, "all of them together may not go");
        let two: HashSet<PathBuf> = all.iter().filter(|p| !p.starts_with(home.join("Movies"))).cloned().collect();
        assert!(last_copies(&copies, &two).is_empty());
        // Going with its folder counts as going.
        let folder: HashSet<PathBuf> = [home.join("Desktop/x"), home.join("Downloads/a.mov"), copies[0][0].path.clone()].into();
        assert_eq!(last_copies(&copies, &folder).len(), 2);
        // The copy that would stay was changed, so it is no copy any more.
        std::fs::write(&copies[0][0].path, "new").unwrap();
        assert_eq!(last_copies(&copies, &two), two);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn downloads_leave_out_what_is_still_arriving() {
        let home = home("down");
        for rel in ["Downloads/a.dmg", "Downloads/film.mkv.crdownload", "Downloads/.hidden", "Downloads/folder/x.zip"] {
            put(&home, rel, 1);
        }
        put(&home, "Documents/app.pkg", 3);
        let (shown, _) = find(&home, &[], vec![home.join("Documents/app.pkg"), home.join("Downloads/folder/x.dmg")], &|_, _| {});
        let mut names: Vec<_> = shown.downloads.iter().map(|r| (r.name.as_str(), r.kind)).collect();
        names.sort();
        assert_eq!(names, [("a.dmg", "Disk image"), ("app.pkg", "Installer"), ("folder", "Folder")]);
        assert!(shown.downloads.iter().all(|r| r.at > 1_600_000_000));
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn device_backups_are_read_and_the_newest_is_marked() {
        let home = home("phones");
        for (dir, name, id, day) in [("one", "My iPhone", "AA", "2026-12-14"), ("one-20260302", "My iPhone", "AA", "2026-03-02"), ("two", "iPad", "BB", "2025-08-20")] {
            let d = home.join(safety::BACKUPS).join(dir);
            std::fs::create_dir_all(&d).unwrap();
            std::fs::write(d.join("Info.plist"), format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Device Name</key><string>{name}</string><key>Unique Identifier</key><string>{id}</string><key>Last Backup Date</key><date>{day}T10:00:00Z</date></dict></plist>")).unwrap();
        }
        std::fs::create_dir_all(home.join(safety::BACKUPS).join("not a backup")).unwrap();
        let (list, closed) = phones(&home);
        assert!(!closed);
        assert_eq!(list.iter().map(|r| (r.name.as_str(), r.newest)).collect::<Vec<_>>(), [("My iPhone", true), ("My iPhone", false), ("iPad", true)]);
        std::fs::remove_dir_all(&home).unwrap();
    }

    #[test]
    fn reads_spotlight_dates() {
        assert_eq!(seconds("1970-01-02 00:00:01 +0000"), Some(86_401));
        assert_eq!(seconds("2026-12-21 14:09:31 +0000"), Some(1_797_862_171));
        assert_eq!(seconds("(null)"), None);
        let text = "kMDItemDateAdded    = 1970-01-02 00:00:00 +0000\nkMDItemLastUsedDate = (null)\nkMDItemDateAdded    = (null)\nkMDItemLastUsedDate = 1970-01-03 00:00:00 +0000\n";
        assert_eq!(read_dates(text, 2), [(Some(86_400), None), (None, Some(172_800))]);
        assert_eq!(read_dates(text, 3), [(None, None); 3]);
    }

    /// Looks at this Mac and prints what it finds: cargo test forgotten::tests::this_mac -- --ignored --nocapture
    #[test]
    #[ignore = "reads this Mac"]
    fn this_mac() {
        let home = PathBuf::from(std::env::var_os("HOME").unwrap());
        let start = std::time::Instant::now();
        let (s, copies) = find(&home, &[], Vec::new(), &|_, _| {});
        println!("{:?} closed {:?} phones closed {}", start.elapsed(), s.closed, s.phones_closed);
        for (what, rows) in [("large", &s.large), ("downloads", &s.downloads), ("phones", &s.phones)] {
            println!("{what}: {}", rows.len());
            for r in rows.iter().take(8) { println!("  {} | {} | {} | {} | {} {}", r.name, r.folder, r.size, r.kind, r.word, r.at); }
        }
        println!("copies: {} groups", copies.len());
        for g in s.twins.iter().take(6) { println!("  {}", g.iter().map(|r| format!("{}/{} ({})", r.folder, r.name, r.size)).collect::<Vec<_>>().join("  =  ")); }
        for h in crate::startup::list(&home).unwrap() { println!("{h:?}"); }
    }
}
