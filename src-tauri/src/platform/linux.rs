//! Linux provider: /sys, /proc, /etc and .desktop files. Commands are only used
//! when present and never need root.

use super::*;
use crate::util::{in_path, read_trim, run, spawn_detached};
use std::path::Path;
use std::time::Duration;

const T: Duration = Duration::from_secs(4);

pub fn os_extra() -> OsExtra {
    let desktop = std::env::var("XDG_CURRENT_DESKTOP")
        .or_else(|_| std::env::var("DESKTOP_SESSION"))
        .ok()
        .filter(|s| !s.is_empty())
        .map(|de| match std::env::var("XDG_SESSION_TYPE") {
            Ok(t) if !t.is_empty() => format!("{} ({t})", de.replace(':', " / ")),
            _ => de,
        });
    let os_release = std::fs::read_to_string("/etc/os-release").unwrap_or_default();
    let field = |k: &str| {
        os_release.lines().find_map(|l| l.strip_prefix(&format!("{k}="))).map(|v| v.trim_matches('"').to_string())
    };
    // The age of the root file system's lost+found / installer log is the best install date we have.
    let install_date = ["/var/log/installer", "/lost+found", "/root"].iter().find_map(|p| {
        std::fs::metadata(p).ok()?.created().ok()?.duration_since(std::time::UNIX_EPOCH).ok().map(|d| d.as_secs())
    });
    OsExtra {
        name: field("PRETTY_NAME").or_else(|| field("NAME")),
        display_version: field("VERSION_CODENAME").filter(|s| !s.is_empty()).map(|c| {
            let mut ch = c.chars();
            ch.next().map(|f| f.to_uppercase().collect::<String>() + ch.as_str()).unwrap_or_default()
        }),
        build: field("BUILD_ID").or_else(|| field("VERSION_ID")),
        edition: field("VARIANT"),
        install_date,
        desktop,
        model: read_trim("/sys/class/dmi/id/product_name").or_else(|| read_trim("/sys/firmware/devicetree/base/model")),
    }
}

pub fn security() -> Vec<SecurityItem> {
    let mut items = Vec::new();

    // Firewall: ufw, firewalld, then a generic nftables/iptables check.
    let ufw = std::fs::read_to_string("/etc/ufw/ufw.conf").ok();
    let firewalld = if in_path("firewall-cmd") { run("firewall-cmd", &["--state"], T) } else { None };
    items.push(if let Some(conf) = ufw.as_ref().filter(|_| in_path("ufw")) {
        if conf.lines().any(|l| l.trim().eq_ignore_ascii_case("ENABLED=yes")) {
            SecurityItem::new("firewall", "Firewall", "on", "ufw enabled")
        } else {
            SecurityItem::new("firewall", "Firewall", "off", "ufw installed but disabled")
        }
    } else if let Some(state) = firewalld {
        if state.contains("running") {
            SecurityItem::new("firewall", "Firewall", "on", "firewalld running")
        } else {
            SecurityItem::new("firewall", "Firewall", "off", "firewalld not running")
        }
    } else if in_path("nft") || in_path("iptables") {
        SecurityItem::new("firewall", "Firewall", "unknown", "nftables/iptables present, rules need root to read")
    } else {
        SecurityItem::new("firewall", "Firewall", "off", "No firewall front-end found")
    });

    // Mandatory access control.
    let apparmor = read_trim("/sys/module/apparmor/parameters/enabled").is_some_and(|v| v == "Y");
    let selinux = read_trim("/sys/fs/selinux/enforce");
    items.push(match (selinux.as_deref(), apparmor) {
        (Some("1"), _) => SecurityItem::new("mac", "SELinux", "on", "Enforcing"),
        (Some(_), _) => SecurityItem::new("mac", "SELinux", "partial", "Permissive"),
        (None, true) => SecurityItem::new("mac", "AppArmor", "on", "Enabled"),
        (None, false) => SecurityItem::new("mac", "Access control", "off", "Neither SELinux nor AppArmor active"),
    });

    // Secure Boot from the EFI variable (last byte 1 = on).
    let efi = Path::new("/sys/firmware/efi").exists();
    let sb = std::fs::read_dir("/sys/firmware/efi/efivars").ok().and_then(|rd| {
        rd.flatten()
            .find(|e| e.file_name().to_string_lossy().starts_with("SecureBoot-"))
            .and_then(|e| std::fs::read(e.path()).ok())
            .and_then(|b| b.last().copied())
    });
    items.push(match (efi, sb) {
        (_, Some(1)) => SecurityItem::new("secureboot", "Secure Boot", "on", "UEFI Secure Boot enabled"),
        (true, Some(_)) => SecurityItem::new("secureboot", "Secure Boot", "off", "UEFI Secure Boot disabled"),
        (true, None) => SecurityItem::new("secureboot", "Secure Boot", "unknown", "UEFI system, state not readable"),
        (false, _) => SecurityItem::new("secureboot", "Secure Boot", "off", "Not supported (legacy BIOS boot)"),
    });

    // Disk encryption: any dm-crypt mapping counts.
    let luks = std::fs::read_dir("/sys/block").ok().is_some_and(|rd| {
        rd.flatten().any(|e| {
            read_trim(&format!("/sys/block/{}/dm/uuid", e.file_name().to_string_lossy()))
                .is_some_and(|u| u.starts_with("CRYPT-"))
        })
    });
    items.push(if luks {
        SecurityItem::new("encryption", "Disk encryption", "on", "dm-crypt / LUKS volume active")
    } else {
        SecurityItem::new("encryption", "Disk encryption", "off", "No encrypted volume found")
    });

    // Automatic updates.
    let apt = std::fs::read_to_string("/etc/apt/apt.conf.d/20auto-upgrades").unwrap_or_default();
    let dnf_timer = Path::new("/etc/systemd/system/timers.target.wants/dnf-automatic.timer").exists()
        || Path::new("/etc/systemd/system/timers.target.wants/dnf-automatic-install.timer").exists();
    items.push(if apt.contains("Unattended-Upgrade \"1\"") || dnf_timer {
        SecurityItem::new("updates", "Automatic updates", "on", "Unattended upgrades enabled")
    } else {
        SecurityItem::new("updates", "Automatic updates", "unknown", "No unattended upgrade service found")
    });

    // Kernel lockdown, shown as information.
    if let Some(lock) = read_trim("/sys/kernel/security/lockdown") {
        let active = lock.split_whitespace().find(|w| w.starts_with('[')).unwrap_or("[none]").trim_matches(['[', ']']);
        items.push(SecurityItem::new(
            "lockdown",
            "Kernel lockdown",
            if active == "none" { "info" } else { "on" },
            format!("Mode: {active}"),
        ));
    }
    items
}

fn parse_desktop(path: &Path, source: &str) -> Option<App> {
    let text = std::fs::read_to_string(path).ok()?;
    let mut in_entry = false;
    let (mut name, mut kind, mut hidden, mut version) = (None, None, false, String::new());
    for line in text.lines() {
        let line = line.trim();
        if line.starts_with('[') {
            in_entry = line == "[Desktop Entry]";
            continue;
        }
        if !in_entry {
            continue;
        }
        if let Some(v) = line.strip_prefix("Name=") {
            name.get_or_insert_with(|| v.to_string());
        } else if let Some(v) = line.strip_prefix("Type=") {
            kind = Some(v.to_string());
        } else if line == "NoDisplay=true" || line == "Hidden=true" {
            hidden = true;
        } else if let Some(v) = line.strip_prefix("X-AppImage-Version=") {
            version = v.to_string();
        }
    }
    if hidden || kind.as_deref() != Some("Application") {
        return None;
    }
    Some(App { name: name?, version, publisher: String::new(), source: source.into() })
}

pub fn software() -> Software {
    let mut apps = Vec::new();
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = [
        ("/usr/share/applications".to_string(), "System"),
        ("/usr/local/share/applications".to_string(), "Local"),
        ("/var/lib/flatpak/exports/share/applications".to_string(), "Flatpak"),
        (format!("{home}/.local/share/flatpak/exports/share/applications"), "Flatpak"),
        ("/var/lib/snapd/desktop/applications".to_string(), "Snap"),
        (format!("{home}/.local/share/applications"), "User"),
    ];
    for (dir, source) in dirs {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "desktop") {
                if let Some(app) = parse_desktop(&p, source) {
                    apps.push(app);
                }
            }
        }
    }
    sort_apps(&mut apps);

    let mut packages = Vec::new();
    if let Ok(status) = std::fs::read_to_string("/var/lib/dpkg/status") {
        let n = status.split("\n\n").filter(|b| b.contains("Status: install ok installed")).count();
        packages.push(("dpkg".to_string(), n));
    }
    if let Ok(rd) = std::fs::read_dir("/var/lib/pacman/local") {
        packages.push(("pacman".to_string(), rd.flatten().filter(|e| e.path().is_dir()).count()));
    }
    if in_path("rpm") && !Path::new("/var/lib/dpkg/status").exists() {
        if let Some(out) = run("rpm", &["-qa"], Duration::from_secs(10)) {
            packages.push(("rpm".to_string(), out.lines().count()));
        }
    }
    for (name, dir) in [("flatpak", "/var/lib/flatpak/app"), ("snap", "/snap")] {
        if let Ok(rd) = std::fs::read_dir(dir) {
            let n = rd.flatten().filter(|e| e.file_name() != "bin" && e.path().is_dir()).count();
            if n > 0 {
                packages.push((name.to_string(), n));
            }
        }
    }
    Software { apps, packages }
}

/// Each tool lists candidate programs; the first one found on PATH is used.
const TOOLS: &[(&str, &str, &str, &[&str])] = &[
    ("monitor", "System Monitor", "activity", &["gnome-system-monitor", "plasma-systemmonitor", "ksysguard", "xfce4-taskmanager", "mate-system-monitor", "lxtask"]),
    ("disks", "Disks", "drive", &["gnome-disks", "partitionmanager", "gparted", "kdiskmark"]),
    ("events", "Logs", "log", &["gnome-logs", "ksystemlog"]),
    ("terminal", "Terminal", "terminal", &["x-terminal-emulator", "gnome-terminal", "kgx", "ptyxis", "konsole", "xfce4-terminal", "tilix", "alacritty", "kitty", "xterm"]),
    ("files", "Files", "folder", &["nautilus", "dolphin", "thunar", "nemo", "caja", "pcmanfm"]),
    ("settings", "Settings", "settings", &["gnome-control-center", "systemsettings", "xfce4-settings-manager", "cinnamon-settings", "mate-control-center"]),
    ("software", "Software Center", "package", &["gnome-software", "plasma-discover", "mintinstall", "pamac-manager"]),
    ("devices", "Hardware Info", "chip", &["hardinfo2", "hardinfo", "kinfocenter", "cpu-x"]),
];

fn resolve(id: &str) -> Option<&'static str> {
    TOOLS.iter().find(|t| t.0 == id)?.3.iter().copied().find(|p| in_path(p))
}

pub fn tools() -> Vec<Tool> {
    TOOLS.iter().map(|(id, label, icon, _)| Tool { id, label, icon, available: resolve(id).is_some() }).collect()
}

pub fn open_tool(id: &str) -> Result<(), String> {
    let program = resolve(id).ok_or("no matching program is installed")?;
    spawn_detached(program, &[])
}

pub fn reveal(path: &Path) -> Result<(), String> {
    let dir = path.parent().unwrap_or(path).to_string_lossy().into_owned();
    spawn_detached("xdg-open", &[&dir])
}
