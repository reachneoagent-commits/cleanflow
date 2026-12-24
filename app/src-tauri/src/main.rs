#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
//! Window, menu bar and status reading. The screens' commands are in `tools`.

mod ai;
mod forgotten;
mod jobs;
mod meter;
mod safety;
mod startup;
mod tools;
mod trace;

use std::collections::HashMap;
use std::process::Command;

use tauri::menu::{Menu, MenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, PhysicalPosition, Rect, WindowEvent};

/// Passed by the login item, so starting the Mac does not open a window.
const HIDDEN: &str = "--hidden";

/// Brings the window up, on a given screen when the panel asks for one.
#[tauri::command]
fn open_main(app: AppHandle, screen: Option<String>) {
    if let Some(screen) = screen {
        let _ = app.emit_to("main", "goto", screen);
    }
    if let Some(panel) = app.get_webview_window("panel") {
        let _ = panel.hide();
    }
    if let Some(window) = app.get_webview_window("main") {
        let _ = window.show();
        let _ = window.unminimize();
        let _ = window.set_focus();
    }
}

/// Shows the panel under the menu bar icon, or hides it if it is already open.
fn toggle_panel(app: &AppHandle, icon: Rect) {
    let Some(panel) = app.get_webview_window("panel") else { return };
    if panel.is_visible().unwrap_or(false) {
        let _ = panel.hide();
        return;
    }
    let at = icon.position.to_physical::<f64>(1.0);
    let size = icon.size.to_physical::<f64>(1.0);
    if let Ok(width) = panel.outer_size().map(|s| f64::from(s.width)) {
        let mut x = at.x + size.width / 2.0 - width / 2.0;
        if let Ok(Some(screen)) = app.monitor_from_point(at.x, at.y) {
            let left = f64::from(screen.position().x);
            let right = left + f64::from(screen.size().width);
            x = x.min(right - width - 8.0).max(left + 8.0);
        }
        let _ = panel.set_position(PhysicalPosition::new(x, at.y + size.height + 4.0));
    }
    let _ = panel.show();
    let _ = panel.set_focus();
}

fn menu_bar_icon(app: &AppHandle) -> tauri::Result<()> {
    let menu = Menu::with_items(
        app,
        &[
            &MenuItem::with_id(app, "open", "Open Cleanflow", true, None::<&str>)?,
            &MenuItem::with_id(app, "trash", "Trash…", true, None::<&str>)?,
            &MenuItem::with_id(app, "quit", "Quit Cleanflow", true, None::<&str>)?,
        ],
    )?;
    TrayIconBuilder::with_id("main")
        .icon_templated(tauri::include_image!("icons/tray.png"))
        .tooltip("Cleanflow")
        .menu(&menu)
        .show_menu_on_left_click(false)
        .on_menu_event(|app, event| match event.id().as_ref() {
            "open" => open_main(app.clone(), None),
            "trash" => open_main(app.clone(), Some("trash".into())),
            "quit" => app.exit(0),
            _ => {}
        })
        .on_tray_icon_event(|tray, event| {
            if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, rect, .. } = event {
                toggle_panel(tray.app_handle(), rect);
            }
        })
        .build(app)?;
    Ok(())
}

fn run(mut command: Command) -> Result<String, String> {
    let out = command.output().map_err(|e| e.to_string())?;
    if !out.status.success() {
        return Err(String::from_utf8_lossy(&out.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&out.stdout).into_owned())
}

#[tauri::command]
async fn status() -> Result<String, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let mut command = Command::new(exe.with_file_name("cleanflow-status"));
        command.arg("--json");
        run(command).map(meter::same_memory)
    })
    .await
    .map_err(|e| e.to_string())?
}

#[derive(serde::Serialize, Clone)]
struct App {
    name: String,
    memory: u64,
    cpu: f64,
}

#[derive(serde::Serialize)]
struct TopApps {
    memory: Vec<App>,
    cpu: Vec<App>,
}

/// Adds up `ps` rows by app, so a browser and its helpers count as one entry.
fn parse(ps: &str) -> Vec<App> {
    let mut apps: HashMap<String, App> = HashMap::new();
    for line in ps.lines() {
        let line = line.trim_start();
        let Some((rss, rest)) = line.split_once(char::is_whitespace) else { continue };
        let Some((cpu, path)) = rest.trim_start().split_once(char::is_whitespace) else { continue };
        let (Ok(rss), Ok(cpu)) = (rss.parse::<u64>(), cpu.parse::<f64>()) else { continue };
        let path = path.trim();
        let name = match path.split_once(".app/") {
            Some((bundle, _)) => bundle.rsplit('/').next().unwrap_or(bundle),
            None => path.rsplit('/').next().unwrap_or(path),
        };
        let app = apps.entry(name.to_string()).or_insert_with(|| App { name: name.to_string(), memory: 0, cpu: 0.0 });
        app.memory += rss * 1024;
        app.cpu += cpu;
    }
    apps.into_values().collect()
}

#[tauri::command]
async fn top_apps() -> Result<TopApps, String> {
    tauri::async_runtime::spawn_blocking(|| {
        let mut command = Command::new("/bin/ps");
        command.args(["-Axo", "rss=,%cpu=,comm="]);
        let mut apps = parse(&run(command)?);
        apps.sort_by(|a, b| b.memory.cmp(&a.memory));
        let memory = apps.iter().take(6).cloned().collect();
        apps.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
        let cpu = apps.into_iter().take(6).collect();
        Ok(TopApps { memory, cpu })
    })
    .await
    .map_err(|e| e.to_string())?
}

/// Keeps this app, and every tool it starts, from downloading cloud files by looking at them.
/// Without this, reading a folder that is only in the cloud can wait for ever.
fn stay_offline() {
    extern "C" {
        fn setiopolicy_np(kind: i32, scope: i32, policy: i32) -> i32;
    }
    const MATERIALIZE_DATALESS_FILES: i32 = 3;
    const PROCESS: i32 = 0;
    const OFF: i32 = 1;
    // SAFETY: a system call that takes three numbers. If it fails, macOS keeps its usual behaviour.
    unsafe { setiopolicy_np(MATERIALIZE_DATALESS_FILES, PROCESS, OFF) };
}

fn main() {
    stay_offline();
    tauri::Builder::default()
        .plugin(tauri_plugin_autostart::init(tauri_plugin_autostart::MacosLauncher::LaunchAgent, Some(vec![HIDDEN])))
        .invoke_handler(tauri::generate_handler![
            status, top_apps, open_main, meter::readings,
            tools::settings_get, tools::settings_set, tools::scan, tools::remove, tools::history, tools::put_back,
            tools::reveal, tools::open_trash, tools::trash_list, tools::trash_erase, tools::trash_empty, tools::trash_back, tools::open_disk_access, tools::apps, tools::app_icon, tools::snapshots, tools::snapshots_delete, tools::pick_path, tools::forgotten, tools::login_items, tools::open_login_settings, tools::removed_apps, tools::updates, tools::update_app, tools::startup,
            tools::set_startup, tools::optimize_list, tools::optimize_run,
            tools::analyze, tools::machine, tools::quit_app, jobs::cancel,
            ai::ai_get, ai::ai_set, ai::ai_key, ai::ai_models, ai::ai_explain
        ])
        .manage(tools::Seen::default())
        .manage(tools::Twins::default())
        .manage(meter::Kept::default())
        .setup(|app| {
            menu_bar_icon(app.handle())?;
            meter::start(app.handle().clone());
            if !std::env::args().any(|a| a == HIDDEN) {
                open_main(app.handle().clone(), None);
            }
            Ok(())
        })
        // Closing a window leaves Cleanflow in the menu bar; the panel also closes on a click elsewhere.
        .on_window_event(|window, event| match event {
            WindowEvent::CloseRequested { api, .. } => {
                api.prevent_close();
                let _ = window.hide();
            }
            WindowEvent::Focused(false) if window.label() == "panel" => {
                let _ = window.hide();
            }
            _ => {}
        })
        .build(tauri::generate_context!())
        .expect("Cleanflow could not start")
        .run(|app, event| {
            // Opening the app again (Dock, Finder, the FlowApps launcher) brings the window back.
            if let tauri::RunEvent::Reopen { .. } = event {
                open_main(app.clone(), None);
            }
            // Scans still running would otherwise go on without the app.
            if let tauri::RunEvent::Exit = event {
                jobs::stop_all();
            }
        });
}

#[cfg(test)]
mod tests {
    #[test]
    fn helpers_are_added_to_their_app() {
        let apps = super::parse(
            "  100 1.5 /Applications/Safari.app/Contents/MacOS/Safari\n 50 0.5 /Applications/Safari.app/Contents/XPCServices/My Helper\n 10 0.0 /usr/sbin/syspolicyd\n",
        );
        let safari = apps.iter().find(|a| a.name == "Safari").unwrap();
        assert_eq!((safari.memory, safari.cpu), (150 * 1024, 2.0));
        assert!(apps.iter().any(|a| a.name == "syspolicyd"));
    }
}
