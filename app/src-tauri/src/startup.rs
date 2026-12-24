//! What starts by itself: background helpers, and the apps macOS opens at login.
//! Helpers of this person can be turned off and on. The rest is shown, and changed in System Settings.

use std::path::{Path, PathBuf};

use plist::{Dictionary, Value};
use serde::Serialize;

use crate::jobs;

type Out<T> = Result<T, String>;

#[derive(Serialize, Debug)]
pub struct Helper {
    /// Its file. Labels can repeat, paths cannot.
    pub path: String,
    pub label: String,
    name: String,
    /// The app it belongs to, for its icon.
    app: String,
    what: String,
    on: bool,
    /// Belongs to the whole Mac, so changing it needs an administrator.
    mac: bool,
    /// The program it starts is no longer there.
    pub gone: bool,
}

fn tool(program: &str, args: &[&str]) -> Out<String> {
    let out = jobs::output(std::process::Command::new(program).args(args))?;
    if out.status.success() { Ok(String::from_utf8_lossy(&out.stdout).into_owned()) } else { Err(String::from_utf8_lossy(&out.stderr).trim().to_string()) }
}

fn domain() -> Out<String> {
    Ok(format!("gui/{}", tool("/usr/bin/id", &["-u"])?.trim()))
}

fn words(info: &Dictionary) -> Vec<&str> {
    info.get("ProgramArguments").and_then(Value::as_array).into_iter().flatten().filter_map(Value::as_string).collect()
}

/// What it runs, when that is one file at a fixed place. `open` starts the app named after it.
fn target(info: &Dictionary) -> Option<PathBuf> {
    let args = words(info);
    let first = info.get("Program").and_then(Value::as_string).or(args.first().copied())?;
    let at = if first == "/usr/bin/open" { args.iter().find(|a| a.ends_with(".app")).copied().unwrap_or(first) } else { first };
    at.starts_with('/').then(|| PathBuf::from(at))
}

/// Whether the program is really gone. A drive that is not connected, or a folder Cleanflow may not see, proves nothing.
fn missing(at: &Path) -> bool {
    !at.starts_with("/Volumes") && matches!(at.symlink_metadata(), Err(e) if e.kind() == std::io::ErrorKind::NotFound) && matches!(at.try_exists(), Ok(false))
}

/// Where that app is.
fn app_path(at: &Path) -> String {
    let all: Vec<&Path> = at.ancestors().filter(|a| a.extension().is_some_and(|e| e == "app")).collect();
    all.last().map(|a| a.to_string_lossy().into_owned()).unwrap_or_default()
}

/// The app a program belongs to: the outermost one, as people know it.
fn app_name(at: &Path) -> Option<String> {
    at.components().find_map(|c| Some(c.as_os_str().to_string_lossy().strip_suffix(".app")?.to_string()))
}

/// "com.docker.vmnetd" as "Docker vmnetd".
fn readable(label: &str) -> String {
    let parts: Vec<&str> = label.split('.').collect();
    if parts.len() < 3 || parts[0].len() > 3 {
        return label.to_string();
    }
    let text = parts[1..].join(" ");
    let mut c = text.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

fn every(info: &Dictionary, mac: bool) -> String {
    let yes = |k: &str| info.get(k).and_then(Value::as_boolean).unwrap_or(false);
    // KeepAlive can also be a set of conditions, and then it is started again when those are met.
    if yes("KeepAlive") || info.get("KeepAlive").is_some_and(|v| v.as_dictionary().is_some()) {
        return "Kept running all the time".into();
    }
    if let Some(s) = info.get("StartInterval").and_then(Value::as_signed_integer).filter(|s| *s > 0) {
        return match s {
            3600 => "Runs every hour".into(),
            s if s % 3600 == 0 && s <= 86_400 => format!("Runs every {} hours", s / 3600),
            s if s < 120 => format!("Runs every {s} seconds"),
            s if s < 7200 => format!("Runs every {} minutes", s / 60),
            s => format!("Runs every {} hours", (s + 1800) / 3600),
        };
    }
    if info.contains_key("StartCalendarInterval") {
        return "Runs at set times".into();
    }
    if yes("RunAtLoad") { if mac { "Starts with the Mac" } else { "Starts when you log in" }.into() } else { "Starts when something needs it".into() }
}

fn read(path: &Path, mac: bool, off: &str) -> Option<Helper> {
    let info = Value::from_file(path).ok()?;
    let info = info.as_dictionary()?;
    let label = info.get("Label").and_then(Value::as_string)?.to_string();
    if label.starts_with("com.apple.") {
        return None;
    }
    let at = target(info);
    let gone = at.as_deref().is_some_and(missing);
    let name = at.as_deref().and_then(app_name).unwrap_or_else(|| readable(&label));
    let is = |state: &str| off.contains(&format!("\"{label}\" => {state}"));
    let on = !is("disabled") && !is("true") && (is("enabled") || is("false") || !info.get("Disabled").and_then(Value::as_boolean).unwrap_or(false));
    Some(Helper { path: path.to_string_lossy().into_owned(), what: every(info, mac), app: at.as_deref().map(app_path).unwrap_or_default(), name, on, mac, gone, label })
}

pub fn list(home: &Path) -> Out<Vec<Helper>> {
    let off = tool("/bin/launchctl", &["print-disabled", &domain()?])?;
    let mut all = Vec::new();
    for (dir, mac) in [(home.join("Library/LaunchAgents"), false), ("/Library/LaunchAgents".into(), false), ("/Library/LaunchDaemons".into(), true)] {
        // Helpers for the whole Mac are kept in another list, which only their own file can stand in for.
        let off = if mac { "" } else { &off };
        for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
            if e.path().extension().is_some_and(|x| x == "plist") {
                all.extend(read(&e.path(), mac, off));
            }
        }
    }
    all.sort_by_key(|h| (!h.gone, h.mac, h.name.to_lowercase(), h.label.clone()));
    Ok(all)
}

/// Turns a helper off or on for this person. Its file stays, so this can always be undone.
pub fn set(home: &Path, label: &str, on: bool) -> Out<()> {
    if !list(home)?.iter().any(|h| h.label == label && !h.mac) {
        return Err("Unknown startup item.".into());
    }
    tool("/bin/launchctl", &[if on { "enable" } else { "disable" }, &format!("{}/{label}", domain()?)]).map(drop)
}

/// The apps macOS opens at login, by name. Only System Events may read this list, so macOS asks the person first.
pub fn logins() -> Out<Vec<(String, String)>> {
    let script = "JSON.stringify(Application('System Events').loginItems().map(i => [i.name() || '', i.path() || '']))";
    let text = tool("/usr/bin/osascript", &["-l", "JavaScript", "-e", script]).map_err(|e| {
        if e == jobs::CANCELLED { e }
        else if e.contains("-1743") { "macOS did not let Cleanflow read the list. You can see it in System Settings.".into() }
        else { format!("The list could not be read. {e}") }
    })?;
    serde_json::from_str(text.trim()).map_err(|e| e.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(inside: &str) -> Dictionary {
        let text = format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict>{inside}</dict></plist>");
        Value::from_reader_xml(text.as_bytes()).unwrap().into_dictionary().unwrap()
    }
    fn runs(args: &[&str]) -> Dictionary {
        info(&format!("<key>ProgramArguments</key><array>{}</array>", args.iter().map(|a| format!("<string>{a}</string>")).collect::<String>()))
    }

    #[test]
    fn knows_when_the_program_is_really_gone() {
        let gone = |d: Dictionary| target(&d).is_some_and(|t| missing(&t));
        assert!(gone(runs(&["/Applications/No Such App 1.app/Contents/MacOS/x"])));
        assert!(gone(runs(&["/usr/bin/open", "/Applications/No Such App 1.app"])));
        for there in [&["/bin/sh", "-c", "/nowhere/x"][..], &["/usr/bin/open", "-a", "Whatever"], &["relative/tool"], &["/Volumes/Not Connected 1/tool"], &[]] {
            assert!(!gone(runs(there)), "{there:?}");
        }
    }

    #[test]
    fn says_when_it_runs() {
        assert_eq!(every(&info("<key>KeepAlive</key><true/><key>RunAtLoad</key><true/>"), false), "Kept running all the time");
        assert_eq!(every(&info("<key>StartInterval</key><integer>7200</integer><key>KeepAlive</key><false/>"), false), "Runs every 2 hours");
        assert_eq!(every(&info("<key>StartInterval</key><integer>3600</integer>"), false), "Runs every hour");
        assert_eq!(every(&info("<key>RunAtLoad</key><true/>"), false), "Starts when you log in");
        assert_eq!(every(&info("<key>RunAtLoad</key><true/>"), true), "Starts with the Mac");
        assert_eq!((readable("com.docker.vmnetd"), readable("VPNFlow"), readable("cleanflow.x.y")), ("Docker vmnetd".into(), "VPNFlow".into(), "cleanflow.x.y".into()));
        assert_eq!(app_name(Path::new("/Applications/zoom.us.app/Contents/Library/ZoomUpdater.app/x")).as_deref(), Some("zoom.us"));
    }

    #[test]
    fn reads_whether_it_is_on() {
        let file = std::env::temp_dir().join(format!("cf-agent-{}.plist", std::process::id()));
        let write = |more: &str| std::fs::write(&file, format!("<?xml version=\"1.0\"?><plist version=\"1.0\"><dict><key>Label</key><string>a.b</string>{more}</dict></plist>")).unwrap();
        write("");
        assert!(read(&file, false, "").unwrap().on);
        assert!(!read(&file, false, "\"a.b\" => disabled").unwrap().on);
        assert!(read(&file, false, "\"a.b.c\" => disabled").unwrap().on);
        write("<key>Disabled</key><true/>");
        assert!(!read(&file, false, "").unwrap().on);
        assert!(read(&file, false, "\"a.b\" => enabled").unwrap().on);
        std::fs::remove_file(&file).unwrap();
    }
}
