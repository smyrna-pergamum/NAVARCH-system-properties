//! Windows provider: registry reads plus one PowerShell/CIM probe for the
//! Security Center data that has no registry equivalent. No admin rights needed.

use super::*;
use crate::util::{run, spawn_detached};
use std::time::Duration;
use winreg::enums::{HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE, KEY_READ, KEY_WOW64_32KEY, KEY_WOW64_64KEY};
use winreg::RegKey;

fn hklm(path: &str) -> Option<RegKey> {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY).ok()
}
fn s(key: &RegKey, name: &str) -> Option<String> {
    key.get_value::<String, _>(name).ok().map(|v| v.trim().to_string()).filter(|v| !v.is_empty())
}
fn d(key: &RegKey, name: &str) -> Option<u32> {
    key.get_value::<u32, _>(name).ok()
}

pub fn os_extra() -> OsExtra {
    let mut out = OsExtra::default();
    let Some(k) = hklm(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion") else { return out };
    let build: Option<String> = s(&k, "CurrentBuild").or_else(|| s(&k, "CurrentBuildNumber"));
    let build_no: u32 = build.as_deref().and_then(|b| b.parse().ok()).unwrap_or(0);
    // ProductName still says "Windows 10" on Windows 11; the build number tells them apart.
    out.name = s(&k, "ProductName").map(|n| if build_no >= 22000 { n.replace("Windows 10", "Windows 11") } else { n });
    out.display_version = s(&k, "DisplayVersion").or_else(|| s(&k, "ReleaseId"));
    out.build = build.map(|b| match d(&k, "UBR") { Some(ubr) => format!("{b}.{ubr}"), None => b });
    out.edition = s(&k, "EditionID");
    out.install_date = d(&k, "InstallDate").map(u64::from).filter(|v| *v > 0);
    out
}

#[derive(serde::Deserialize, Default)]
struct Probe {
    #[serde(default)]
    av: serde_json::Value,
    #[serde(default)]
    bitlocker: Option<i64>,
}

const PROBE: &str = "$ErrorActionPreference='SilentlyContinue';\
$av=@(Get-CimInstance -Namespace root/SecurityCenter2 -ClassName AntivirusProduct | ForEach-Object { @{name=$_.displayName; state=[int64]$_.productState} });\
$bl=$null; try { $bl=(New-Object -ComObject Shell.Application).NameSpace($env:SystemDrive + '\\').Self.ExtendedProperty('System.Volume.BitLockerProtection') } catch {};\
@{av=$av; bitlocker=$bl} | ConvertTo-Json -Compress -Depth 4";

pub fn security() -> Vec<SecurityItem> {
    let mut items = Vec::new();

    // Firewall: group policy wins over the local setting.
    let profiles = [("DomainProfile", "Domain"), ("StandardProfile", "Private"), ("PublicProfile", "Public")];
    let mut on = Vec::new();
    let mut off = Vec::new();
    for (key, label) in profiles {
        let policy = hklm(&format!(r"SOFTWARE\Policies\Microsoft\WindowsFirewall\{key}")).and_then(|k| d(&k, "EnableFirewall"));
        let local = hklm(&format!(r"SYSTEM\CurrentControlSet\Services\SharedAccess\Parameters\FirewallPolicy\{key}"))
            .and_then(|k| d(&k, "EnableFirewall"));
        match policy.or(local) {
            Some(1) => on.push(label),
            Some(_) => off.push(label),
            None => {}
        }
    }
    items.push(match (on.is_empty(), off.is_empty()) {
        (true, true) => SecurityItem::new("firewall", "Firewall", "unknown", "Could not read the firewall profiles"),
        (false, true) => SecurityItem::new("firewall", "Firewall", "on", format!("{} profiles on", on.join(", "))),
        (true, false) => SecurityItem::new("firewall", "Firewall", "off", "All profiles off"),
        (false, false) => SecurityItem::new("firewall", "Firewall", "partial", format!("Off for {}", off.join(", "))),
    });

    // Antivirus, from Windows Security Center (covers third-party products too).
    let probe: Probe = run("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", PROBE], Duration::from_secs(12))
        .and_then(|out| serde_json::from_str(&out).ok())
        .unwrap_or_default();
    let products: Vec<(String, i64)> = match &probe.av {
        serde_json::Value::Array(list) => list.iter().collect::<Vec<_>>(),
        v @ serde_json::Value::Object(_) => vec![v],
        _ => vec![],
    }
    .into_iter()
    .filter_map(|v| Some((v.get("name")?.as_str()?.to_string(), v.get("state")?.as_i64()?)))
    .collect();
    // productState: bits 12-15 = enabled, bits 4-7 = signatures out of date.
    let active = products.iter().find(|(_, st)| (st >> 12) & 0x1 == 1);
    match (products.is_empty(), active) {
        (true, _) => items.push(SecurityItem::new("antivirus", "Antivirus", "unknown", "Security Center did not answer")),
        (false, Some((name, st))) => {
            items.push(SecurityItem::new("antivirus", "Antivirus", "on", name.clone()));
            let fresh = (st >> 4) & 0xF == 0;
            items.push(SecurityItem::new(
                "definitions",
                "Virus definitions",
                if fresh { "on" } else { "off" },
                if fresh { "Up to date" } else { "Out of date" },
            ));
        }
        (false, None) => items.push(SecurityItem::new(
            "antivirus",
            "Antivirus",
            "off",
            format!("{} installed, real-time protection off", products[0].0),
        )),
    }

    // User Account Control.
    let uac = hklm(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System");
    items.push(match uac.as_ref().and_then(|k| d(k, "EnableLUA")) {
        Some(0) => SecurityItem::new("uac", "User Account Control", "off", "Disabled"),
        Some(_) => {
            let level = uac.as_ref().and_then(|k| d(k, "ConsentPromptBehaviorAdmin"));
            let detail = match level {
                Some(0) => "On, never notify (admin)",
                Some(2) => "On, always notify",
                _ => "On, notify on app changes",
            };
            SecurityItem::new("uac", "User Account Control", if level == Some(0) { "partial" } else { "on" }, detail)
        }
        None => SecurityItem::new("uac", "User Account Control", "unknown", "Not readable"),
    });

    // Secure Boot.
    items.push(match hklm(r"SYSTEM\CurrentControlSet\Control\SecureBoot\State").and_then(|k| d(&k, "UEFISecureBootEnabled")) {
        Some(1) => SecurityItem::new("secureboot", "Secure Boot", "on", "UEFI Secure Boot enabled"),
        Some(_) => SecurityItem::new("secureboot", "Secure Boot", "off", "UEFI Secure Boot disabled"),
        None => SecurityItem::new("secureboot", "Secure Boot", "off", "Not supported (legacy BIOS boot)"),
    });

    // Memory integrity (HVCI).
    let hvci = hklm(r"SYSTEM\CurrentControlSet\Control\DeviceGuard\Scenarios\HypervisorEnforcedCodeIntegrity").and_then(|k| d(&k, "Enabled"));
    items.push(match hvci {
        Some(1) => SecurityItem::new("hvci", "Memory integrity", "on", "Core isolation on"),
        _ => SecurityItem::new("hvci", "Memory integrity", "off", "Core isolation off"),
    });

    // Drive encryption of the system drive.
    let drive = std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into());
    items.push(match probe.bitlocker {
        Some(1) | Some(6) => SecurityItem::new("encryption", "BitLocker", "on", format!("{drive} encrypted")),
        Some(3) => SecurityItem::new("encryption", "BitLocker", "partial", format!("{drive} encrypting")),
        Some(5) => SecurityItem::new("encryption", "BitLocker", "partial", format!("{drive} protection suspended")),
        Some(2) => SecurityItem::new("encryption", "BitLocker", "off", format!("{drive} not encrypted")),
        _ => SecurityItem::new("encryption", "BitLocker", "unknown", "Not available on this edition"),
    });

    items
}

pub fn software() -> Software {
    let mut apps = Vec::new();
    let sources = [
        (HKEY_LOCAL_MACHINE, KEY_WOW64_64KEY, "System"),
        (HKEY_LOCAL_MACHINE, KEY_WOW64_32KEY, "System (32-bit)"),
        (HKEY_CURRENT_USER, 0, "User"),
    ];
    for (root, view, source) in sources {
        let Ok(base) = RegKey::predef(root)
            .open_subkey_with_flags(r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall", KEY_READ | view)
        else {
            continue;
        };
        for name in base.enum_keys().flatten() {
            let Ok(k) = base.open_subkey(&name) else { continue };
            let Some(display) = s(&k, "DisplayName") else { continue };
            // Hide updates, patches and components that "Apps & features" also hides.
            if d(&k, "SystemComponent") == Some(1) || s(&k, "ParentKeyName").is_some() || s(&k, "ReleaseType").is_some() {
                continue;
            }
            apps.push(App {
                name: display,
                version: s(&k, "DisplayVersion").unwrap_or_default(),
                publisher: s(&k, "Publisher").unwrap_or_default(),
                source: source.into(),
            });
        }
    }
    sort_apps(&mut apps);
    Software { apps, packages: vec![] }
}

const TOOLS: &[(&str, &str, &str, &str)] = &[
    ("monitor", "Task Manager", "activity", "taskmgr.exe"),
    ("devices", "Device Manager", "chip", "devmgmt.msc"),
    ("disks", "Disk Management", "drive", "diskmgmt.msc"),
    ("services", "Services", "layers", "services.msc"),
    ("events", "Event Viewer", "log", "eventvwr.msc"),
    ("tasks", "Task Scheduler", "clock", "taskschd.msc"),
    ("registry", "Registry Editor", "database", "regedit.exe"),
    ("terminal", "Terminal", "terminal", "cmd.exe"),
    ("sysinfo", "System Information", "info", "msinfo32.exe"),
    ("protection", "System Protection", "shield", "SystemPropertiesProtection.exe"),
    ("remote", "Remote Desktop", "monitor", "mstsc.exe"),
    ("settings", "Settings", "settings", "ms-settings:"),
];

pub fn tools() -> Vec<Tool> {
    TOOLS.iter().map(|(id, label, icon, _)| Tool { id, label, icon, available: true }).collect()
}

pub fn open_tool(id: &str) -> Result<(), String> {
    let (_, _, _, target) = TOOLS.iter().find(|t| t.0 == id).ok_or("unknown tool")?;
    // `start` goes through ShellExecute, which shows the UAC prompt for tools that need it.
    spawn_detached("cmd.exe", &["/C", "start", "", target])
}

pub fn reveal(path: &std::path::Path) -> Result<(), String> {
    use std::os::windows::process::CommandExt;
    std::process::Command::new("explorer.exe")
        .raw_arg(format!("/select,\"{}\"", path.display()))
        .spawn()
        .map(|_| ())
        .map_err(|e| e.to_string())
}
