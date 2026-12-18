//! Live GPU and memory use, drawn beside the menu bar icon in two small lines.

use std::collections::{HashMap, VecDeque};
use std::process::Command;
use std::sync::Mutex;
use std::time::{Duration, Instant};

use tauri::image::Image;
use serde::Serialize;
use tauri::{AppHandle, Manager};

use crate::tools;

const ICON: Image<'static> = tauri::include_image!("icons/tray.png");

fn read(program: &str, args: &[&str]) -> Option<String> {
    let out = Command::new(program).args(args).output().ok()?;
    out.status.success().then(|| String::from_utf8_lossy(&out.stdout).into_owned())
}

/// Five minutes of readings, one every two seconds.
const KEPT: usize = 150;

/// Replaces the engine's memory figure (total less what is free for use) with the Activity Monitor one,
/// so the menu bar, panel and screens agree. Left as it was if anything cannot be read.
pub fn same_memory(status: String) -> String {
    let used = read("/usr/bin/vm_stat", &[]).and_then(|s| memory_from(&s)).map(|(a, w, c)| a + w + c);
    with_memory(&status, used).unwrap_or(status)
}

fn with_memory(status: &str, used: Option<u64>) -> Option<String> {
    let mut all: serde_json::Value = serde_json::from_str(status).ok()?;
    let memory = all.get_mut("memory")?;
    let total = memory["total"].as_u64().filter(|t| *t > 0)?;
    let used = used?.min(total);
    memory["used"] = used.into();
    memory["available"] = (total - used).into();
    memory["used_percent"] = (used as f64 * 100.0 / total as f64).into();
    Some(all.to_string())
}

#[derive(Serialize, Clone, Default)]
pub struct Sample {
    gpu: Option<u64>,
    cpu: Option<u64>,
    ram: Option<u64>,
}

/// The latest reading in full. Anything the Mac does not report is left empty.
#[derive(Serialize, Clone, Default)]
pub struct Now {
    renderer: Option<u64>,
    tiler: Option<u64>,
    gpu_memory: Option<u64>,
    gpu_cores: Option<u64>,
    user: Option<u64>,
    system: Option<u64>,
    load: Option<f64>,
    cores: Option<u64>,
    app: Option<u64>,
    wired: Option<u64>,
    compressed: Option<u64>,
    total: Option<u64>,
    swap: Option<u64>,
    /// Apps using the graphics chip most since the last reading, in percent of its time.
    gpu_apps: Vec<(String, f64)>,
}

#[derive(Serialize, Clone, Default)]
pub struct Readings {
    history: VecDeque<Sample>,
    now: Now,
}

#[derive(Default)]
pub struct Kept(Mutex<Readings>);

#[tauri::command]
pub fn readings(kept: tauri::State<'_, Kept>) -> Readings {
    kept.0.lock().unwrap().clone()
}

/// The highest number after `"name"=` in the driver's text, one for each graphics chip.
fn counter(ioreg: &str, name: &str) -> Option<u64> {
    ioreg.split(&format!("\"{name}\"")).skip(1)
        .filter_map(|rest| rest.trim_start_matches([' ', '=']).split(|c: char| !c.is_ascii_digit()).next()?.parse().ok())
        .max()
}

/// The busiest graphics chip, from the driver's own counter. No password needed.
fn gpu_from(ioreg: &str) -> Option<u64> {
    counter(ioreg, "Device Utilization %")
}

/// Graphics time each app has used so far, in nanoseconds, from the driver's list of its clients.
fn gpu_time(ioreg: &str) -> HashMap<String, u64> {
    let mut apps = HashMap::new();
    for client in ioreg.split("+-o ") {
        // "IOUserClientCreator" = "pid 415, WindowServer"
        let Some(name) = client.split("\"IOUserClientCreator\" = \"pid ").nth(1)
            .and_then(|rest| rest.split_once(", "))
            .and_then(|(_, rest)| rest.split_once('"'))
            .map(|(name, _)| name) else { continue };
        let used: u64 = client.split("\"accumulatedGPUTime\"=").skip(1)
            .filter_map(|rest| rest.split(|c: char| !c.is_ascii_digit()).next()?.parse::<u64>().ok())
            .sum();
        *apps.entry(name.to_string()).or_insert(0) += used;
    }
    apps
}

/// The six apps that used the most graphics time between two readings.
fn busiest(before: &HashMap<String, u64>, after: &HashMap<String, u64>, nanos: u128) -> Vec<(String, f64)> {
    if nanos == 0 {
        return Vec::new();
    }
    let mut apps: Vec<(String, f64)> = after.iter().filter_map(|(name, now)| {
        let used = now.saturating_sub(*before.get(name)?);
        (used > 0).then(|| (name.clone(), (used as f64 * 100.0 / nanos as f64).min(100.0)))
    }).collect();
    apps.sort_by(|a, b| b.1.total_cmp(&a.1));
    apps.truncate(6);
    apps
}

/// Bytes used by apps, kept in place (wired) and compressed, as Activity Monitor counts them.
fn memory_from(vm_stat: &str) -> Option<(u64, u64, u64)> {
    let page: u64 = vm_stat.split("page size of ").nth(1)?.split(' ').next()?.parse().ok()?;
    let count = |name: &str| -> Option<u64> {
        vm_stat.lines().find_map(|l| l.strip_prefix(name)?.strip_prefix(':'))?.trim().trim_end_matches('.').parse().ok()
    };
    let apps = count("Anonymous pages")?.saturating_sub(count("Pages purgeable")?);
    Some((apps * page, count("Pages wired down")? * page, count("Pages occupied by compressor")? * page))
}

fn percent(used: u64, total: u64) -> Option<u64> {
    (total > 0).then(|| (used * 100 + total / 2) / total)
}

/// The last row of `iostat`: user, system and idle share, then the load over one minute.
fn cpu_from(iostat: &str) -> Option<(u64, u64, f64)> {
    let row: Vec<&str> = iostat.lines().last()?.split_whitespace().collect();
    Some((row.first()?.parse().ok()?, row.get(1)?.parse().ok()?, row.get(3)?.parse().ok()?))
}

/// "used = 214.31M" from `sysctl vm.swapusage`.
fn swap_from(text: &str) -> Option<u64> {
    let used = text.split("used = ").nth(1)?.split_whitespace().next()?;
    let (number, unit) = used.split_at(used.len().checked_sub(1)?);
    let times = match unit { "K" => 1024.0, "M" => 1048576.0, "G" => 1073741824.0, _ => return None };
    Some((number.parse::<f64>().ok()? * times) as u64)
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
/// Each dot is 2 pixels, so a letter and its space take 12.
const CELL: u32 = 12;
/// Where the figures start: a narrow gap after "GPU".
const VALUE: u32 = 3 * CELL + 6;

/// The icon, then the two lines. The width fits "100%" and never changes, so neighbours do not jump.
fn draw(gpu: Option<u64>, ram: Option<u64>) -> Image<'static> {
    let left = HEIGHT + 4;
    let width = left + VALUE + 4 * CELL - 2;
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
        let spots = name.chars().zip((0..).step_by(CELL as usize)).chain(value.chars().zip((VALUE..).step_by(CELL as usize)));
        for (c, at) in spots {
            for (row, bits) in glyph(c).into_iter().enumerate() {
                for col in (0..5).filter(|col| bits & (16 >> col) != 0) {
                    let (x, y) = (left + at + col * 2, 2 + line as u32 * 18 + row as u32 * 2);
                    for (dx, dy) in [(0, 0), (1, 0), (0, 1), (1, 1)] {
                        put(x + dx, y + dy, 255);
                    }
                }
            }
        }
    }
    Image::new_owned(rgba, width, HEIGHT)
}

/// Reads the Mac about every two seconds, for the graphs and, when the setting is on, the menu bar.
pub fn start(app: AppHandle) {
    std::thread::spawn(move || {
        let number = |name: &str| read("/usr/sbin/sysctl", &["-n", name]).and_then(|s| s.trim().parse::<u64>().ok());
        let (total, cores) = (number("hw.memsize"), number("hw.ncpu"));
        let mut showing = false;
        let mut before: Option<(Instant, HashMap<String, u64>)> = None;
        loop {
            // iostat watches the processor for one second, so it sets half the pace.
            let cpu = read("/usr/sbin/iostat", &["-n0", "-c", "2", "-w", "1"]).and_then(|s| cpu_from(&s));
            let gpu = read("/usr/sbin/ioreg", &["-r", "-d", "1", "-c", "IOAccelerator"]).unwrap_or_default();
            let memory = read("/usr/bin/vm_stat", &[]).and_then(|s| memory_from(&s));
            let clients = read("/usr/sbin/ioreg", &["-r", "-c", "AGXDeviceUserClient", "-d", "1", "-w", "0"]).unwrap_or_default();
            let (at, used) = (Instant::now(), gpu_time(&clients));
            let gpu_apps = before.as_ref().map_or_else(Vec::new, |(then, old)| busiest(old, &used, at.duration_since(*then).as_nanos()));
            before = Some((at, used));
            let sample = Sample {
                gpu: gpu_from(&gpu),
                cpu: cpu.map(|(user, system, _)| user + system),
                ram: memory.and_then(|(a, w, c)| percent(a + w + c, total?)),
            };
            {
                let kept = app.state::<Kept>();
                let mut all = kept.0.lock().unwrap();
                all.now = Now {
                    renderer: counter(&gpu, "Renderer Utilization %"),
                    tiler: counter(&gpu, "Tiler Utilization %"),
                    gpu_memory: counter(&gpu, "In use system memory"),
                    gpu_cores: counter(&gpu, "gpu-core-count"),
                    user: cpu.map(|c| c.0),
                    system: cpu.map(|c| c.1),
                    load: cpu.map(|c| c.2),
                    cores,
                    app: memory.map(|m| m.0),
                    wired: memory.map(|m| m.1),
                    compressed: memory.map(|m| m.2),
                    total,
                    swap: read("/usr/sbin/sysctl", &["-n", "vm.swapusage"]).and_then(|s| swap_from(&s)),
                    gpu_apps,
                };
                all.history.push_back(sample.clone());
                if all.history.len() > KEPT {
                    all.history.pop_front();
                }
            }
            if let Some(tray) = app.tray_by_id("main") {
                if tools::meter_on(&app) {
                    let _ = tray.set_icon_templated(Some(draw(sample.gpu, sample.ram)));
                    let say = |v: Option<u64>| v.map_or("unknown".to_string(), |v| format!("{v}%"));
                    let _ = tray.set_tooltip(Some(format!("Cleanflow: GPU {}, memory {}", say(sample.gpu), say(sample.ram))));
                    showing = true;
                } else if showing {
                    let _ = tray.set_icon_templated(Some(ICON));
                    let _ = tray.set_tooltip(Some("Cleanflow"));
                    showing = false;
                }
            }
            std::thread::sleep(Duration::from_secs(1));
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
        let (a, w, c) = memory_from(vm).unwrap();
        assert_eq!(percent(a + w + c, 100 * 16384), Some(50));
        assert_eq!(memory_from("changed"), None);
        assert_eq!(cpu_from("      cpu    load average\n us sy id   1m   5m   15m\n  7  4 89  3.38 3.54 5.09\n"), Some((7, 4, 3.38)));
        assert_eq!(swap_from("total = 1024.00M  used = 214.00M  free = 1.00M"), Some(214 * 1048576));
        assert_eq!(counter(r#""gpu-core-count" = 40"#, "gpu-core-count"), Some(40));
    }

    #[test]
    fn the_picture_has_a_fixed_size() {
        for image in [draw(None, None), draw(Some(100), Some(7))] {
            assert_eq!((image.width(), image.height()), (128, 36));
            assert_eq!(image.rgba().len(), 128 * 36 * 4);
        }
    }

    #[test]
    fn each_apps_graphics_time_is_added_up() {
        let list = r#"+-o A  <class AGXDeviceUserClient>
  "AppUsage" = ({"API"="Metal","accumulatedGPUTime"=100},{"API"="Metal","accumulatedGPUTime"=50})
  "IOUserClientCreator" = "pid 1, WindowServer"
+-o B  <class AGXDeviceUserClient>
  "AppUsage" = ({"API"="Metal","accumulatedGPUTime"=10})
  "IOUserClientCreator" = "pid 1, WindowServer""#;
        let now = gpu_time(list);
        assert_eq!(now["WindowServer"], 160);
        let before = HashMap::from([("WindowServer".to_string(), 60)]);
        assert_eq!(busiest(&before, &now, 1000), [("WindowServer".to_string(), 10.0)]);
    }

    #[test]
    fn the_screens_get_the_same_memory_figure() {
        let out = with_memory(r#"{"memory":{"total":200,"used":90,"available":110,"used_percent":45.0,"pressure":"normal"},"x":1}"#, Some(78)).unwrap();
        assert!(out.contains(r#""used":78"#) && out.contains(r#""available":122"#) && out.contains(r#""used_percent":39.0"#) && out.contains(r#""x":1"#), "{out}");
        assert_eq!(with_memory("not json", Some(1)), None);
    }

    /// Prints the live readings: cargo test live_readings -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_readings() {
        let gpu = read("/usr/sbin/ioreg", &["-r", "-d", "1", "-c", "IOAccelerator"]).unwrap();
        println!("GPU {:?} cores {:?} mem {:?} CPU {:?} memory {:?} swap {:?}", gpu_from(&gpu), counter(&gpu, "gpu-core-count"), counter(&gpu, "In use system memory"),
            cpu_from(&read("/usr/sbin/iostat", &["-n0", "-c", "2", "-w", "1"]).unwrap()), memory_from(&read("/usr/bin/vm_stat", &[]).unwrap()), swap_from(&read("/usr/sbin/sysctl", &["-n", "vm.swapusage"]).unwrap()));
        let time = || gpu_time(&read("/usr/sbin/ioreg", &["-r", "-c", "AGXDeviceUserClient", "-d", "1", "-w", "0"]).unwrap());
        let (first, at) = (time(), Instant::now());
        std::thread::sleep(Duration::from_secs(2));
        let second = time();
        println!("GPU apps {:?}", busiest(&first, &second, at.elapsed().as_nanos()));
        std::fs::write(std::env::temp_dir().join("cleanflow-meter.rgba"), draw(Some(22), Some(39)).rgba()).unwrap();
    }
}
