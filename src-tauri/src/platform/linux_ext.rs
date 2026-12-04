//! Linux: list pages, kernel parameter browser, remote access and system protection.

use super::*;
use crate::util::{in_path, port_open, read_trim, run, size};
use std::path::{Path, PathBuf};
use std::time::Duration;

const T: Duration = Duration::from_secs(15);

fn pci_class(code: &str) -> &'static str {
    match code.get(2..4).unwrap_or("") {
        "01" => "Storage controller",
        "02" => "Network controller",
        "03" => "Display controller",
        "04" => "Multimedia",
        "05" => "Memory controller",
        "06" => "Bridge",
        "07" => "Communication",
        "08" => "System peripheral",
        "09" => "Input device",
        "0c" => "Serial bus controller",
        "0d" => "Wireless controller",
        "10" => "Encryption controller",
        "11" => "Signal processing",
        _ => "PCI device",
    }
}

pub fn devices() -> Table {
    let mut t = Table::new(&["Device", "Class", "Manufacturer", "Status"]);
    // PCI: names from lspci when available, otherwise vendor:device IDs from sysfs.
    let lspci: Vec<Vec<String>> = if in_path("lspci") {
        run("lspci", &["-mm"], T)
            .unwrap_or_default()
            .lines()
            .map(|l| l.split('"').map(str::trim).filter(|s| !s.is_empty()).map(str::to_string).collect())
            .collect()
    } else {
        Vec::new()
    };
    if let Ok(rd) = std::fs::read_dir("/sys/bus/pci/devices") {
        for e in rd.flatten() {
            let p = e.path();
            let slot = e.file_name().to_string_lossy().into_owned();
            let class = read_trim(&format!("{}/class", p.display())).unwrap_or_default();
            let driver = std::fs::read_link(p.join("driver")).ok().and_then(|l| l.file_name().map(|f| f.to_string_lossy().into_owned()));
            let short = slot.split_once(':').map(|(_, s)| s.to_string()).unwrap_or(slot.clone());
            let named = lspci.iter().find(|f| f.first().is_some_and(|s| short.ends_with(s.as_str())));
            let (name, maker) = match named {
                Some(f) if f.len() >= 4 => (f[3].clone(), f[2].clone()),
                _ => (
                    format!(
                        "PCI {}:{}",
                        read_trim(&format!("{}/vendor", p.display())).unwrap_or_default().trim_start_matches("0x"),
                        read_trim(&format!("{}/device", p.display())).unwrap_or_default().trim_start_matches("0x")
                    ),
                    String::new(),
                ),
            };
            let class_name = named.and_then(|f| f.get(1).cloned()).unwrap_or_else(|| pci_class(class.trim_start_matches("0x")).to_string());
            let status = match driver {
                Some(d) => format!("OK ({d})"),
                None => "No driver".to_string(),
            };
            t.rows.push(vec![name, class_name, maker, status]);
        }
    }
    // USB devices that report a product string.
    if let Ok(rd) = std::fs::read_dir("/sys/bus/usb/devices") {
        for e in rd.flatten() {
            let p = e.path();
            let Some(product) = read_trim(&format!("{}/product", p.display())) else { continue };
            if product.contains("Host Controller") || product.starts_with("xHCI") {
                continue;
            }
            let maker = read_trim(&format!("{}/manufacturer", p.display())).unwrap_or_default();
            t.rows.push(vec![product, "USB device".into(), maker, "OK".into()]);
        }
    }
    // Input devices.
    if let Ok(text) = std::fs::read_to_string("/proc/bus/input/devices") {
        for block in text.split("\n\n") {
            if let Some(name) = block.lines().find_map(|l| l.strip_prefix("N: Name=")) {
                let name = name.trim_matches('"').to_string();
                if !name.is_empty() && !t.rows.iter().any(|r| r[0] == name) {
                    t.rows.push(vec![name, "Input device".into(), String::new(), "OK".into()]);
                }
            }
        }
    }
    t.rows.sort_by(|a, b| a[1].cmp(&b[1]).then(a[0].cmp(&b[0])));
    if lspci.is_empty() {
        t.note = Some("Install pciutils (lspci) to see PCI device names".into());
    }
    t
}

pub fn physical_disks() -> Table {
    let mut t = Table::new(&["Disk", "Model", "Type", "Size", "Partitions", "Status"]);
    let Ok(rd) = std::fs::read_dir("/sys/block") else { return t.with_note("Could not read /sys/block") };
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if ["loop", "ram", "zram", "dm-", "sr", "fd", "md"].iter().any(|p| name.starts_with(p)) {
            continue;
        }
        let base = format!("/sys/block/{name}");
        let sectors: u64 = read_trim(&format!("{base}/size")).and_then(|s| s.parse().ok()).unwrap_or(0);
        if sectors == 0 {
            continue;
        }
        let rotational = read_trim(&format!("{base}/queue/rotational")).as_deref() == Some("1");
        let removable = read_trim(&format!("{base}/removable")).as_deref() == Some("1");
        let kind = if name.starts_with("nvme") {
            "NVMe SSD"
        } else if removable {
            "Removable"
        } else if rotational {
            "HDD"
        } else {
            "SSD"
        };
        let parts = std::fs::read_dir(&base)
            .map(|rd| rd.flatten().filter(|p| p.file_name().to_string_lossy().starts_with(&name)).count())
            .unwrap_or(0);
        let state = read_trim(&format!("{base}/device/state")).unwrap_or_else(|| "running".into());
        t.rows.push(vec![
            format!("/dev/{name}"),
            read_trim(&format!("{base}/device/model")).unwrap_or_default(),
            kind.into(),
            size(sectors * 512),
            parts.to_string(),
            if state == "running" || state == "live" { "OK".into() } else { state },
        ]);
    }
    t.rows.sort();
    t
}

pub fn services() -> Table {
    let mut t = Table::new(&["Service", "Description", "Status", "Startup", "Load"]);
    if !in_path("systemctl") {
        return t.with_note("systemd is not available on this system");
    }
    let startup: std::collections::HashMap<String, String> = run("systemctl", &["list-unit-files", "--type=service", "--no-legend", "--no-pager"], T)
        .unwrap_or_default()
        .lines()
        .filter_map(|l| {
            let mut it = l.split_whitespace();
            Some((it.next()?.to_string(), it.next()?.to_string()))
        })
        .collect();
    for line in run("systemctl", &["list-units", "--type=service", "--all", "--no-legend", "--plain", "--no-pager"], T)
        .unwrap_or_default()
        .lines()
    {
        let f: Vec<&str> = line.split_whitespace().collect();
        if f.len() < 4 {
            continue;
        }
        let unit = f[0].trim_start_matches('●').to_string();
        t.rows.push(vec![
            unit.trim_end_matches(".service").to_string(),
            f[4..].join(" "),
            f[3].to_string(),
            startup.get(&unit).cloned().unwrap_or_default(),
            f[1].to_string(),
        ]);
    }
    t
}

pub fn events() -> Table {
    let mut t = Table::new(&["Time", "Level", "Log", "Source", "Event ID", "Message"]);
    if !in_path("journalctl") {
        return t.with_note("journalctl is not available; no systemd journal to read");
    }
    let out = run("journalctl", &["-n", "200", "-p", "0..4", "--no-pager", "-o", "json"], T).unwrap_or_default();
    for line in out.lines() {
        let Ok(v) = serde_json::from_str::<serde_json::Value>(line) else { continue };
        let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
        let us: u64 = s("__REALTIME_TIMESTAMP").parse().unwrap_or(0);
        let level = match s("PRIORITY").as_str() {
            "0" | "1" | "2" => "Critical",
            "3" => "Error",
            _ => "Warning",
        };
        let msg = match v.get("MESSAGE") {
            Some(serde_json::Value::String(m)) => m.lines().next().unwrap_or("").to_string(),
            _ => "(binary message)".into(),
        };
        let source = if s("SYSLOG_IDENTIFIER").is_empty() { s("_COMM") } else { s("SYSLOG_IDENTIFIER") };
        t.rows.push(vec![format_time(us / 1_000_000), level.into(), s("_TRANSPORT"), source, s("_PID"), msg]);
    }
    t.rows.reverse();
    t.note = Some(if t.rows.is_empty() {
        "No entries visible. Add your user to the systemd-journal or adm group to read system logs.".into()
    } else {
        "Latest critical, error and warning entries from the systemd journal".into()
    });
    t
}

/// Formats Unix seconds as local "YYYY-MM-DD HH:MM:SS" using `date` when present.
fn format_time(secs: u64) -> String {
    run("date", &["-d", &format!("@{secs}"), "+%Y-%m-%d %H:%M:%S"], Duration::from_secs(2)).unwrap_or_else(|| secs.to_string())
}

pub fn tasks() -> Table {
    let mut t = Table::new(&["Task", "Schedule", "Status", "Source"]);
    if in_path("systemctl") {
        let json = run("systemctl", &["list-timers", "--all", "--no-pager", "-o", "json"], T);
        if let Some(list) = json.and_then(|j| serde_json::from_str::<Vec<serde_json::Value>>(&j).ok()) {
            for v in list {
                let s = |k: &str| v.get(k).and_then(|x| x.as_str()).unwrap_or("").to_string();
                let next = v.get("next").and_then(|x| x.as_u64()).filter(|n| *n > 0).map(|n| format_time(n / 1_000_000));
                t.rows.push(vec![
                    s("unit").trim_end_matches(".timer").to_string(),
                    format!("runs {}", s("activates")),
                    next.map(|n| format!("Next {n}")).unwrap_or_else(|| "Waiting".into()),
                    "systemd timer".into(),
                ]);
            }
        } else {
            for line in run("systemctl", &["list-timers", "--all", "--no-legend", "--no-pager"], T).unwrap_or_default().lines() {
                let f: Vec<&str> = line.split_whitespace().collect();
                if let Some(i) = f.iter().position(|w| w.ends_with(".timer")) {
                    t.rows.push(vec![
                        f[i].trim_end_matches(".timer").to_string(),
                        format!("runs {}", f.get(i + 1).unwrap_or(&"")),
                        "Scheduled".into(),
                        "systemd timer".into(),
                    ]);
                }
            }
        }
    }
    let mut cron_files: Vec<PathBuf> = vec![PathBuf::from("/etc/crontab")];
    if let Ok(rd) = std::fs::read_dir("/etc/cron.d") {
        cron_files.extend(rd.flatten().map(|e| e.path()));
    }
    for f in cron_files {
        let Ok(text) = std::fs::read_to_string(&f) else { continue };
        for line in text.lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#') && !l.contains('=')) {
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 7 {
                t.rows.push(vec![parts[6..].join(" "), parts[..5].join(" "), format!("as {}", parts[5]), f.display().to_string()]);
            }
        }
    }
    for period in ["hourly", "daily", "weekly", "monthly"] {
        if let Ok(rd) = std::fs::read_dir(format!("/etc/cron.{period}")) {
            for e in rd.flatten().filter(|e| !e.file_name().to_string_lossy().starts_with('.')) {
                t.rows.push(vec![e.file_name().to_string_lossy().into_owned(), period.into(), "Scheduled".into(), format!("/etc/cron.{period}")]);
            }
        }
    }
    if in_path("crontab") {
        for line in run("crontab", &["-l"], Duration::from_secs(3)).unwrap_or_default().lines() {
            let line = line.trim();
            if line.is_empty() || line.starts_with('#') || line.contains('=') {
                continue;
            }
            let parts: Vec<&str> = line.split_whitespace().collect();
            if parts.len() >= 6 {
                t.rows.push(vec![parts[5..].join(" "), parts[..5].join(" "), "Scheduled".into(), "User crontab".into()]);
            }
        }
    }
    t
}

/// Browses /proc/sys (the values `sysctl` shows), read only.
pub fn tree(path: &str) -> Result<TreeLevel, String> {
    let segs = safe_segments(path)?;
    let dir = segs.iter().fold(PathBuf::from("/proc/sys"), |p, s| p.join(s));
    let mut level = TreeLevel { path: segs.join("/"), ..Default::default() };
    if segs.is_empty() {
        level.note = Some("Kernel parameters from /proc/sys (the values sysctl shows), read only".into());
    }
    let rd = std::fs::read_dir(&dir).map_err(|e| format!("cannot open {}: {e}", dir.display()))?;
    for e in rd.flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        let p = e.path();
        if p.is_dir() {
            level.keys.push(name);
        } else if let Ok(v) = std::fs::read_to_string(&p) {
            let v = v.trim().replace(['\t', '\n'], " ");
            let kind = if v.split_whitespace().all(|w| w.parse::<i64>().is_ok()) && !v.is_empty() { "integer" } else { "text" };
            level.values.push((name, kind.into(), v.chars().take(400).collect()));
        }
    }
    level.keys.sort();
    level.values.sort_by(|a, b| a.0.cmp(&b.0));
    Ok(level)
}

pub fn tree_label() -> &'static str {
    "Kernel Parameters"
}

fn unit_active(names: &[&str]) -> Option<bool> {
    if !in_path("systemctl") {
        return None;
    }
    Some(names.iter().any(|n| run("systemctl", &["is-active", n], Duration::from_secs(3)).as_deref() == Some("active")))
}

pub fn remote() -> Vec<SecurityItem> {
    let ssh = port_open(22) || unit_active(&["ssh", "sshd"]).unwrap_or(false);
    let rdp = port_open(3389);
    let vnc = port_open(5900) || port_open(5901);
    let gnome_rd = unit_active(&["gnome-remote-desktop"]).unwrap_or(false);
    vec![
        SecurityItem::new("ssh", "SSH server", if ssh { "on" } else { "off" }, if ssh { "sshd running · port 22" } else { "Not running" }),
        SecurityItem::new("rdp", "Remote Desktop (RDP)", if rdp { "on" } else { "off" }, if rdp { "Port 3389 listening (xrdp / GNOME)" } else { "No RDP server listening" }),
        SecurityItem::new("vnc", "VNC", if vnc { "on" } else { "off" }, if vnc { "VNC server listening" } else { "No VNC server listening" }),
        SecurityItem::new(
            "gnome",
            "Desktop sharing",
            if gnome_rd { "on" } else { "off" },
            if gnome_rd { "gnome-remote-desktop active" } else { "Not active" },
        ),
    ]
}

pub fn protection() -> Vec<SecurityItem> {
    let mut items = Vec::new();
    let timeshift = Path::new("/etc/timeshift/timeshift.json").exists() || Path::new("/etc/timeshift.json").exists();
    items.push(SecurityItem::new(
        "timeshift",
        "Timeshift",
        if timeshift { "on" } else if in_path("timeshift") { "partial" } else { "off" },
        if timeshift { "Configured" } else if in_path("timeshift") { "Installed, not configured" } else { "Not installed" },
    ));
    let snapper: Vec<String> = std::fs::read_dir("/etc/snapper/configs")
        .map(|rd| rd.flatten().map(|e| e.file_name().to_string_lossy().into_owned()).collect())
        .unwrap_or_default();
    items.push(SecurityItem::new(
        "snapper",
        "Snapper snapshots",
        if snapper.is_empty() { "off" } else { "on" },
        if snapper.is_empty() { "No snapper configuration".to_string() } else { format!("Configs: {}", snapper.join(", ")) },
    ));
    let mounts = std::fs::read_to_string("/proc/mounts").unwrap_or_default();
    let root_fs = mounts.lines().map(|l| l.split_whitespace().collect::<Vec<_>>()).find(|f| f.get(1) == Some(&"/")).and_then(|f| f.get(2).map(|s| s.to_string()));
    let snap_fs = matches!(root_fs.as_deref(), Some("btrfs") | Some("zfs"));
    items.push(SecurityItem::new(
        "fs",
        "Snapshot-capable root",
        if snap_fs { "on" } else { "info" },
        format!("Root file system: {}", root_fs.unwrap_or_else(|| "unknown".into())),
    ));
    let dejadup = in_path("deja-dup");
    items.push(SecurityItem::new(
        "backup",
        "Backup tool",
        if dejadup || in_path("borg") || in_path("restic") { "info" } else { "off" },
        if dejadup { "Déjà Dup installed" } else if in_path("borg") { "BorgBackup installed" } else if in_path("restic") { "restic installed" } else { "No backup tool found" },
    ));
    let rescue = std::fs::read_dir("/boot").map(|rd| rd.flatten().any(|e| e.file_name().to_string_lossy().contains("rescue"))).unwrap_or(false);
    items.push(SecurityItem::new(
        "recovery",
        "Rescue kernel",
        if rescue { "on" } else { "info" },
        if rescue { "Rescue boot entry present in /boot" } else { "No rescue kernel in /boot" },
    ));
    items
}
