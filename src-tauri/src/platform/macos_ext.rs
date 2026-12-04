//! macOS: list pages, preferences browser, remote access and system protection.

use super::*;
use crate::util::{port_open, run, size};
use std::path::PathBuf;
use std::time::Duration;

const T: Duration = Duration::from_secs(25);

fn s(v: &serde_json::Value, k: &str) -> String {
    v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string()
}

fn walk_items(v: &serde_json::Value, class: &str, rows: &mut Vec<Vec<String>>) {
    let Some(items) = v.get("_items").and_then(|i| i.as_array()) else { return };
    for item in items {
        let name = s(item, "_name");
        if !name.is_empty() {
            let maker = ["manufacturer", "spdisplays_vendor", "vendor_id", "coreaudio_device_manufacturer"]
                .iter()
                .map(|k| s(item, k))
                .find(|m| !m.is_empty())
                .unwrap_or_default();
            rows.push(vec![name, class.to_string(), maker, "OK".into()]);
        }
        walk_items(item, class, rows);
    }
}

pub fn devices() -> Table {
    let mut t = Table::new(&["Device", "Class", "Manufacturer", "Status"]);
    let types = [
        ("SPUSBDataType", "USB"),
        ("SPThunderboltDataType", "Thunderbolt"),
        ("SPBluetoothDataType", "Bluetooth"),
        ("SPAudioDataType", "Audio"),
        ("SPDisplaysDataType", "Display"),
        ("SPCameraDataType", "Camera"),
        ("SPNVMeDataType", "Storage"),
        ("SPSerialATADataType", "Storage"),
    ];
    let mut args = vec!["-json", "-detailLevel", "mini"];
    args.extend(types.iter().map(|t| t.0));
    let Some(v) = run("system_profiler", &args, Duration::from_secs(40)).and_then(|o| serde_json::from_str::<serde_json::Value>(&o).ok()) else {
        return t.with_note("system_profiler did not answer");
    };
    for (key, class) in types {
        if let Some(list) = v.get(key).and_then(|l| l.as_array()) {
            for top in list {
                let name = s(top, "_name");
                let maker = s(top, "spdisplays_vendor");
                if !name.is_empty() && class != "USB" && class != "Bluetooth" {
                    t.rows.push(vec![name, class.into(), maker, "OK".into()]);
                }
                walk_items(top, class, &mut t.rows);
            }
        }
    }
    t.rows.sort_by(|a, b| a[1].cmp(&b[1]).then(a[0].cmp(&b[0])));
    t.rows.dedup();
    t
}

pub fn physical_disks() -> Table {
    let mut t = Table::new(&["Disk", "Content", "Size", "Partitions", "Status"]);
    let Some(out) = run("diskutil", &["list", "-plist"], T) else { return t.with_note("diskutil did not answer") };
    let Ok(v) = plist::from_bytes::<plist::Dictionary>(out.as_bytes()) else { return t.with_note("Could not parse diskutil output") };
    if let Some(list) = v.get("AllDisksAndPartitions").and_then(|l| l.as_array()) {
        for d in list.iter().filter_map(|d| d.as_dictionary()) {
            let get = |k: &str| d.get(k).and_then(|x| x.as_string()).unwrap_or("").to_string();
            let bytes = d.get("Size").and_then(|x| x.as_unsigned_integer()).unwrap_or(0);
            let parts = d.get("Partitions").and_then(|p| p.as_array()).map(|p| p.len()).unwrap_or(0)
                + d.get("APFSVolumes").and_then(|p| p.as_array()).map(|p| p.len()).unwrap_or(0);
            t.rows.push(vec![format!("/dev/{}", get("DeviceIdentifier")), get("Content"), size(bytes), parts.to_string(), "OK".into()]);
        }
    }
    t
}

pub fn services() -> Table {
    let mut t = Table::new(&["Service", "PID", "Status", "Last exit"]);
    for line in run("launchctl", &["list"], T).unwrap_or_default().lines().skip(1) {
        let f: Vec<&str> = line.split('\t').collect();
        if f.len() < 3 {
            continue;
        }
        let running = f[0] != "-";
        t.rows.push(vec![f[2].into(), if running { f[0].into() } else { String::new() }, if running { "running".into() } else { "stopped".into() }, f[1].into()]);
    }
    t.rows.sort_by(|a, b| a[0].to_lowercase().cmp(&b[0].to_lowercase()));
    t.note = Some("Jobs loaded in your launchd session".into());
    t
}

pub fn events() -> Table {
    let mut t = Table::new(&["Time", "Level", "Log", "Source", "Event ID", "Message"]);
    let out = run(
        "log",
        &["show", "--last", "20m", "--style", "ndjson", "--predicate", "messageType == error OR messageType == fault"],
        Duration::from_secs(40),
    )
    .unwrap_or_default();
    let lines: Vec<&str> = out.lines().collect();
    for line in lines.iter().rev().take(200) {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let process = s(&v, "processImagePath").rsplit('/').next().unwrap_or("").to_string();
        let level = if s(&v, "messageType") == "Fault" { "Critical" } else { "Error" };
        let time: String = s(&v, "timestamp").chars().take(19).collect();
        let msg = s(&v, "eventMessage").lines().next().unwrap_or("").to_string();
        t.rows.push(vec![time, level.into(), s(&v, "subsystem"), process, s(&v, "processID"), msg]);
    }
    t.note = Some("Errors and faults from the unified log in the last 20 minutes".into());
    t
}

pub fn tasks() -> Table {
    let mut t = Table::new(&["Task", "Schedule", "Status", "Source"]);
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = [
        (format!("{home}/Library/LaunchAgents"), "User agent"),
        ("/Library/LaunchAgents".to_string(), "Global agent"),
        ("/Library/LaunchDaemons".to_string(), "Global daemon"),
    ];
    for (dir, source) in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let Ok(d) = plist::from_file::<_, plist::Dictionary>(e.path()) else { continue };
            let label = d.get("Label").and_then(|v| v.as_string()).map(str::to_string).unwrap_or_else(|| e.file_name().to_string_lossy().into_owned());
            let schedule = if let Some(i) = d.get("StartInterval").and_then(|v| v.as_unsigned_integer()) {
                format!("every {i} s")
            } else if d.contains_key("StartCalendarInterval") {
                "calendar".to_string()
            } else if d.get("RunAtLoad").and_then(|v| v.as_boolean()) == Some(true) {
                "at login / boot".to_string()
            } else if d.contains_key("WatchPaths") {
                "on file change".to_string()
            } else {
                "on demand".to_string()
            };
            let disabled = d.get("Disabled").and_then(|v| v.as_boolean()) == Some(true);
            t.rows.push(vec![label, schedule, if disabled { "disabled".into() } else { "enabled".into() }, source.into()]);
        }
    }
    t
}

fn pref_dir(root: &str) -> Option<PathBuf> {
    match root {
        "User" => Some(PathBuf::from(std::env::var("HOME").unwrap_or_default()).join("Library/Preferences")),
        "System" => Some(PathBuf::from("/Library/Preferences")),
        _ => None,
    }
}

fn describe(v: &plist::Value) -> (String, String) {
    match v {
        plist::Value::String(s) => ("string".into(), s.chars().take(400).collect()),
        plist::Value::Boolean(b) => ("boolean".into(), b.to_string()),
        plist::Value::Integer(i) => ("integer".into(), i.to_string()),
        plist::Value::Real(r) => ("real".into(), r.to_string()),
        plist::Value::Date(d) => ("date".into(), format!("{d:?}")),
        plist::Value::Data(d) => ("data".into(), format!("{} bytes", d.len())),
        plist::Value::Array(a) => ("array".into(), format!("{} items", a.len())),
        plist::Value::Dictionary(d) => ("dictionary".into(), format!("{} keys", d.len())),
        _ => ("value".into(), String::new()),
    }
}

/// Browses preference plists (the domains `defaults` shows), read only.
pub fn tree(path: &str) -> Result<TreeLevel, String> {
    let segs = safe_segments(path)?;
    let mut level = TreeLevel { path: segs.join("/"), ..Default::default() };
    match segs.len() {
        0 => {
            level.keys = vec!["User".into(), "System".into()];
            level.note = Some("Preference domains (what `defaults` reads), read only".into());
        }
        1 => {
            let dir = pref_dir(&segs[0]).ok_or("unknown root")?;
            let rd = std::fs::read_dir(&dir).map_err(|e| e.to_string())?;
            level.keys = rd
                .flatten()
                .filter_map(|e| e.file_name().to_string_lossy().strip_suffix(".plist").map(str::to_string))
                .collect();
            level.keys.sort_by_key(|k| k.to_lowercase());
        }
        _ => {
            let file = pref_dir(&segs[0]).ok_or("unknown root")?.join(format!("{}.plist", segs[1]));
            let mut v: plist::Value = plist::from_file(&file).map_err(|e| e.to_string())?;
            for seg in &segs[2..] {
                v = match v {
                    plist::Value::Dictionary(mut d) => d.remove(seg).ok_or("key not found")?,
                    plist::Value::Array(mut a) => {
                        let i: usize = seg.parse().map_err(|_| "bad index")?;
                        if i >= a.len() {
                            return Err("index out of range".into());
                        }
                        a.swap_remove(i)
                    }
                    _ => return Err("not a container".into()),
                };
            }
            let entries: Vec<(String, plist::Value)> = match v {
                plist::Value::Dictionary(d) => d.into_iter().collect(),
                plist::Value::Array(a) => a.into_iter().enumerate().map(|(i, v)| (i.to_string(), v)).collect(),
                other => vec![("(value)".into(), other)],
            };
            for (k, v) in entries.into_iter().take(3000) {
                if matches!(v, plist::Value::Dictionary(_) | plist::Value::Array(_)) {
                    level.keys.push(k.clone());
                }
                let (kind, data) = describe(&v);
                level.values.push((k, kind, data));
            }
        }
    }
    Ok(level)
}

pub fn tree_label() -> &'static str {
    "Preferences"
}

pub fn remote() -> Vec<SecurityItem> {
    let ssh = port_open(22);
    let vnc = port_open(5900);
    let ard = port_open(3283);
    vec![
        SecurityItem::new("ssh", "Remote Login (SSH)", if ssh { "on" } else { "off" }, if ssh { "Port 22 listening" } else { "Off" }),
        SecurityItem::new("vnc", "Screen Sharing", if vnc { "on" } else { "off" }, if vnc { "Port 5900 listening" } else { "Off" }),
        SecurityItem::new("ard", "Remote Management", if ard { "on" } else { "off" }, if ard { "Apple Remote Desktop agent listening" } else { "Off" }),
    ]
}

pub fn protection() -> Vec<SecurityItem> {
    let mut items = Vec::new();
    let dest = run("tmutil", &["destinationinfo"], T).unwrap_or_default();
    let configured = dest.contains("Name");
    items.push(SecurityItem::new(
        "timemachine",
        "Time Machine",
        if configured { "on" } else { "off" },
        if configured {
            dest.lines().find_map(|l| l.trim().strip_prefix("Name").map(|n| format!("Destination: {}", n.trim_start_matches([' ', ':'])))).unwrap_or_default()
        } else {
            "No backup destination configured".into()
        },
    ));
    let latest = run("tmutil", &["latestbackup"], T);
    items.push(SecurityItem::new(
        "latest",
        "Latest backup",
        if latest.is_some() { "on" } else { "unknown" },
        latest.and_then(|l| l.rsplit('/').next().map(str::to_string)).unwrap_or_else(|| "Not readable (needs Full Disk Access)".into()),
    ));
    let snaps = run("tmutil", &["listlocalsnapshots", "/"], T).map(|o| o.lines().filter(|l| l.contains("com.apple")).count()).unwrap_or(0);
    items.push(SecurityItem::new(
        "snapshots",
        "Local snapshots",
        if snaps > 0 { "on" } else { "info" },
        format!("{snaps} APFS snapshots on the startup disk"),
    ));
    items.push(SecurityItem::new("recovery", "macOS Recovery", "on", "Built in (hold the power button / Cmd-R at startup)"));
    items
}
