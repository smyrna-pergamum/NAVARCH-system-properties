//! macOS provider: built-in command line tools and app bundle Info.plist files.

use super::*;
use crate::util::{run, spawn_detached};
use std::path::Path;
use std::time::Duration;

const T: Duration = Duration::from_secs(6);

pub fn os_extra() -> OsExtra {
    let version = run("sw_vers", &["-productVersion"], T);
    let build = run("sw_vers", &["-buildVersion"], T);
    let major: u32 = version.as_deref().and_then(|v| v.split('.').next()?.parse().ok()).unwrap_or(0);
    let codename = match major {
        26 => "Tahoe",
        15 => "Sequoia",
        14 => "Sonoma",
        13 => "Ventura",
        12 => "Monterey",
        11 => "Big Sur",
        _ => "",
    };
    OsExtra {
        name: version.as_ref().map(|v| format!("macOS {v}")),
        display_version: Some(codename.to_string()).filter(|c| !c.is_empty()),
        build,
        edition: None,
        install_date: None,
        desktop: Some("Aqua".into()),
        model: run("sysctl", &["-n", "hw.model"], T),
    }
}

pub fn security() -> Vec<SecurityItem> {
    let mut items = Vec::new();

    let fw = run("/usr/libexec/ApplicationFirewall/socketfilterfw", &["--getglobalstate"], T).unwrap_or_default();
    items.push(if fw.contains("enabled") {
        SecurityItem::new("firewall", "Firewall", "on", "Application firewall enabled")
    } else if fw.contains("disabled") {
        SecurityItem::new("firewall", "Firewall", "off", "Application firewall disabled")
    } else {
        SecurityItem::new("firewall", "Firewall", "unknown", "Could not read firewall state")
    });

    let fv = run("fdesetup", &["status"], T).unwrap_or_default();
    items.push(if fv.contains("is On") {
        SecurityItem::new("encryption", "FileVault", "on", "Startup disk encrypted")
    } else if fv.contains("progress") {
        SecurityItem::new("encryption", "FileVault", "partial", "Encryption in progress")
    } else if fv.contains("is Off") {
        SecurityItem::new("encryption", "FileVault", "off", "Startup disk not encrypted")
    } else {
        SecurityItem::new("encryption", "FileVault", "unknown", "Could not read FileVault state")
    });

    let sip = run("csrutil", &["status"], T).unwrap_or_default();
    items.push(if sip.contains("enabled") {
        SecurityItem::new("sip", "System Integrity Protection", "on", "Enabled")
    } else if sip.contains("disabled") {
        SecurityItem::new("sip", "System Integrity Protection", "off", "Disabled")
    } else {
        SecurityItem::new("sip", "System Integrity Protection", "unknown", "Could not read SIP state")
    });

    let gk = run("spctl", &["--status"], T).unwrap_or_default();
    items.push(if gk.contains("enabled") {
        SecurityItem::new("gatekeeper", "Gatekeeper", "on", "App assessments enabled")
    } else if gk.contains("disabled") {
        SecurityItem::new("gatekeeper", "Gatekeeper", "off", "App assessments disabled")
    } else {
        SecurityItem::new("gatekeeper", "Gatekeeper", "unknown", "Could not read Gatekeeper state")
    });

    let xprotect = Path::new("/Library/Apple/System/Library/CoreServices/XProtect.bundle").exists()
        || Path::new("/System/Library/CoreServices/XProtect.bundle").exists();
    items.push(if xprotect {
        SecurityItem::new("antivirus", "XProtect", "on", "Built-in malware protection")
    } else {
        SecurityItem::new("antivirus", "XProtect", "unknown", "XProtect bundle not found")
    });

    items
}

fn read_bundle(path: &Path, source: &str) -> Option<App> {
    let info: plist::Dictionary = plist::from_file(path.join("Contents/Info.plist")).ok()?;
    let get = |k: &str| info.get(k).and_then(|v| v.as_string()).map(str::to_string);
    let name = get("CFBundleDisplayName")
        .or_else(|| get("CFBundleName"))
        .or_else(|| path.file_stem().map(|s| s.to_string_lossy().into_owned()))?;
    let id = get("CFBundleIdentifier").unwrap_or_default();
    let publisher = if id.starts_with("com.apple.") { "Apple".to_string() } else { id };
    Some(App {
        name,
        version: get("CFBundleShortVersionString").or_else(|| get("CFBundleVersion")).unwrap_or_default(),
        publisher,
        source: source.into(),
    })
}

pub fn software() -> Software {
    let mut apps = Vec::new();
    let home = std::env::var("HOME").unwrap_or_default();
    let dirs = [
        ("/Applications".to_string(), "Applications"),
        ("/Applications/Utilities".to_string(), "Utilities"),
        ("/System/Applications".to_string(), "System"),
        ("/System/Applications/Utilities".to_string(), "System"),
        (format!("{home}/Applications"), "User"),
    ];
    for (dir, source) in dirs {
        let Ok(entries) = std::fs::read_dir(&dir) else { continue };
        for e in entries.flatten() {
            let p = e.path();
            if p.extension().is_some_and(|x| x == "app") {
                if let Some(app) = read_bundle(&p, source) {
                    apps.push(app);
                }
            }
        }
    }
    sort_apps(&mut apps);
    let mut packages = Vec::new();
    for (name, dir) in [("Homebrew", "/opt/homebrew/Cellar"), ("Homebrew", "/usr/local/Cellar")] {
        if let Ok(rd) = std::fs::read_dir(dir) {
            packages.push((name.to_string(), rd.count()));
            break;
        }
    }
    Software { apps, packages }
}

const TOOLS: &[(&str, &str, &str, &[&str])] = &[
    ("monitor", "Activity Monitor", "activity", &["-a", "Activity Monitor"]),
    ("disks", "Disk Utility", "drive", &["-a", "Disk Utility"]),
    ("events", "Console", "log", &["-a", "Console"]),
    ("sysinfo", "System Information", "info", &["-a", "System Information"]),
    ("terminal", "Terminal", "terminal", &["-a", "Terminal"]),
    ("keychain", "Keychain Access", "key", &["-a", "Keychain Access"]),
    ("protection", "Privacy & Security", "shield", &["x-apple.systempreferences:com.apple.preference.security"]),
    ("settings", "System Settings", "settings", &["-b", "com.apple.systempreferences"]),
];

pub fn tools() -> Vec<Tool> {
    TOOLS.iter().map(|(id, label, icon, _)| Tool { id, label, icon, available: true }).collect()
}

pub fn open_tool(id: &str) -> Result<(), String> {
    let (_, _, _, args) = TOOLS.iter().find(|t| t.0 == id).ok_or("unknown tool")?;
    spawn_detached("open", args)
}

pub fn reveal(path: &Path) -> Result<(), String> {
    let p = path.to_string_lossy();
    spawn_detached("open", &["-R", &p])
}
