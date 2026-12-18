//! Live GPU and memory use, drawn beside the menu bar icon in two small lines.

use std::process::Command;
use std::time::Duration;

use tauri::image::Image;
use tauri::AppHandle;

use crate::tools;

const ICON: Image<'static> = tauri::include_image!("icons/tray.png");

fn read(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// The busiest graphics chip, from the driver's own counter. No password needed.
fn gpu_from(ioreg: &str) -> Option<u64> {
    ioreg.split("\"Device Utilization %\"=").skip(1)
        .filter_map(|rest| rest.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
        .max()
}

/// Used memory as Activity Monitor counts it: app, wired and compressed.
fn ram_from(vm_stat: &str, total: u64) -> Option<u64> {
    let page: u64 = vm_stat.split("page size of ").nth(1)?.split(' ').next()?.parse().ok()?;
    let count = |name: &str| -> Option<u64> {
        vm_stat.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?.trim().trim_end_matches('.').parse().ok()
    };
    let used = count("Anonymous pages")?.saturating_sub(count("Pages purgeable")?)
        + count("Pages wired down")? + count("Pages occupied by compressor")?;
    (total > 0).then(|| (used * page * 100 + total / 2) / total)
}

/// A 5 by 7 dot letter, one row per byte.
fn glyph(c: char) -> [u8; 7] {
    match c {
        '0' => [14, 17, 19, 21, 25, 17, 14],
        '1' => [4, 12, 4, 4, 4, 4, 14],
        '2' => [14, 17, 1, 2, 4, 8, 31],
        '3' => [31, 2, 4, 2, 1, 17, 14],
        '4' => [2, 6, 10, 18, 31, 2, 2],
        '5' => [31, 16, 30, 1, 1, 17, 14],
        '6' => [6, 8, 16, 30, 17, 17, 14],
        '7' => [31, 1, 2, 4, 8, 8, 8],
        '8' => [14, 17, 17, 14, 17, 17, 14],
        '9' => [14, 17, 17, 15, 1, 2, 12],
        '%' => [24, 25, 2, 4, 8, 19, 3],
        'G' => [14, 17, 16, 23, 17, 17, 15],
        'P' => [30, 17, 17, 30, 16, 16, 16],
        'U' => [17, 17, 17, 17, 17, 17, 14],
        'R' => [30, 17, 17, 30, 20, 18, 17],
        'A' => [14, 17, 17, 31, 17, 17, 17],
        'M' => [17, 27, 21, 21, 17, 17, 17],
        '-' => [0, 0, 0, 31, 0, 0, 0],
        _ => [0; 7],
    }
}

const HEIGHT: u32 = 36;
/// Each dot is 2 pixels, so a letter and its space take 12. "GPU 100%" is the longest line.
const CELL: u32 = 12;
const CHARS: u32 = 8;

/// The icon, then the two lines. The width never changes, so neighbours do not jump.
fn draw(gpu: Option<u64>, ram: Option<u64>) -> Image<'static> {
    let left = HEIGHT + 6;
    let width = left + CHARS * CELL;
    let mut rgba = vec![0u8; (width * HEIGHT * 4) as usize];
    let mut put = |x: u32, y: u32, alpha: u8| rgba[((y * width + x) * 4 + 3) as usize] = alpha;
    for y in 0..HEIGHT {
        for x in 0..HEIGHT {
            let (sx, sy) = (x * ICON.width() / HEIGHT, y * ICON.height() / HEIGHT);
            put(x, y, ICON.rgba()[((sy * ICON.width() + sx) * 4 + 3) as usize]);
        }
    }
    for (line, (name, value)) in [("GPU", gpu), ("RAM", ram)].into_iter().enumerate() {
        let value = value.map_or("--".to_string(), |v| format!("{}%", v.min(100)));
        let text = format!("{name}{value:>5}");
        for (i, c) in text.chars().enumerate() {
            for (row, bits) in glyph(c).into_iter().enumerate() {
                for col in (0..5).filter(|col| bits & (16 >> col) != 0) {
                    let (x, y) = (left + i as u32 * CELL + col * 2, 2 + line as u32 * 18 + row as u32 * 2);
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        put(x + dx, y + dy, 255);
                    }
                }
            }
        }
    }
    Image::new_owned(rgba, width, HEIGHT)
}

/// Updates the menu bar every two seconds while the setting is on.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let total = read("/usr/sbin/sysctl", &["-n", "hw.memsize"]).and_then(|s| s.trim().parse().ok()).unwrap_or(0);
        let mut showing = false;
        loop {
            if let Some(tray) = app.tray_by_id("main") {
                if tools::meter_on(&app) {
                    let gpu = read("/usr/sbin/ioreg", &["-r", "-d", "1", "-c", "IOAccelerator"]).and_then(|s| gpu_from(&s));
                    let ram = read("/usr/bin/vm_stat", &[]).and_then(|s| ram_from(&s, total));
                    let _ = tray.set_icon_templated(Some(draw(gpu, ram)));
                    let say = |v: Option<u64>| v.map_or("unknown".to_string(), |v| format!("{v}%"));
                    let _ = tray.set_tooltip(Some(format!("Cleanflow: GPU {}, memory {}", say(gpu), say(ram))));
                    showing = true;
                } else if showing {
                    let _ = tray.set_icon_templated(Some(ICON));
                    let _ = tray.set_tooltip(Some("Cleanflow"));
                    showing = false;
                }
            }
            std::thread::sleep(Duration::from_secs(2));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readings_are_taken_from_the_system_text() {
        assert_eq!(gpu_from(r#""Device Utilization %"=7,"x"=1 "Device Utilization %"=22}"#), Some(22));
        assert_eq!(gpu_from("nothing"), None);
        let vm = "Mach (page size of 16384 bytes)\nPages wired down: 10.\nPages purgeable: 5.\nAnonymous pages: 45.\nPages occupied by compressor: 0.\n";
        assert_eq!(ram_from(vm, 100 * 16384), Some(50));
        assert_eq!(ram_from("changed", 100), None);
    }

    #[test]
    fn the_picture_has_a_fixed_size() {
        for image in [draw(None, None), draw(Some(100), Some(7))] {
            assert_eq!((image.width(), image.height()), (138, 36));
            assert_eq!(image.rgba().len(), 138 * 36 * 4);
        }
    }

    /// Prints the live readings: cargo test live_readings -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_readings() {
        let total = read("/usr/sbin/sysctl", &["-n", "hw.memsize"]).unwrap().trim().parse().unwrap();
        println!("GPU {:?} RAM {:?}", gpu_from(&read("/usr/sbin/ioreg", &["-r", "-d", "1", "-c", "IOAccelerator"]).unwrap()), ram_from(&read("/usr/bin/vm_stat", &[]).unwrap(), total));
        std::fs::write(std::env::temp_dir().join("cleanflow-meter.rgba"), draw(Some(22), Some(39)).rgba()).unwrap();
    }
}
