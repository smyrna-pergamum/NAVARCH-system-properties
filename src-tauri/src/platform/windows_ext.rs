//! Windows: list pages, registry browser, remote access and system protection.

use super::*;
use crate::util::{jstr, port_open, powershell_json, size};
use std::time::Duration;
use winreg::enums::*;
use winreg::RegKey;

const PS_SLOW: Duration = Duration::from_secs(30);

fn hklm(path: &str) -> Option<RegKey> {
    RegKey::predef(HKEY_LOCAL_MACHINE).open_subkey_with_flags(path, KEY_READ | KEY_WOW64_64KEY).ok()
}
fn d(key: &RegKey, name: &str) -> Option<u32> {
    key.get_value::<u32, _>(name).ok()
}

fn ps_rows(script: &str, fields: &[&str]) -> Option<Vec<Vec<String>>> {
    let v = powershell_json(script, PS_SLOW)?;
    Some(
        v.as_array()?
            .iter()
            .map(|o| fields.iter().map(|f| jstr(o, f)).collect::<Vec<_>>())
            .filter(|r| !r[0].is_empty())
            .collect(),
    )
}

fn table_from(columns: &[&str], rows: Option<Vec<Vec<String>>>, failure: &str) -> Table {
    match rows {
        Some(mut rows) => {
            rows.sort_by(|a, b| a[0].to_lowercase().cmp(&b[0].to_lowercase()));
            Table { rows, ..Table::new(columns) }
        }
        None => Table::new(columns).with_note(failure),
    }
}

pub fn devices() -> Table {
    let rows = ps_rows(
        r#"Get-CimInstance Win32_PnPEntity | Where-Object { $_.Name } | ForEach-Object { [pscustomobject]@{ Name=$_.Name; Class=$_.PNPClass; Maker=$_.Manufacturer; Status=$(if ($_.ConfigManagerErrorCode -eq 0) {'OK'} else {"Error $($_.ConfigManagerErrorCode)"}) } } | ConvertTo-Json -Compress"#,
        &["Name", "Class", "Maker", "Status"],
    );
    let mut t = table_from(&["Device", "Class", "Manufacturer", "Status"], rows, "Could not query Plug and Play devices");
    t.rows.sort_by(|a, b| a[1].cmp(&b[1]).then(a[0].cmp(&b[0])));
    t
}

pub fn physical_disks() -> Table {
    let rows = powershell_json(
        "Get-CimInstance Win32_DiskDrive | Select-Object Index,Model,InterfaceType,Size,Partitions,Status | ConvertTo-Json -Compress",
        PS_SLOW,
    )
    .and_then(|v| v.as_array().cloned())
    .map(|list| {
        list.iter()
            .map(|d| {
                vec![
                    format!("Disk {}", jstr(d, "Index")),
                    jstr(d, "Model"),
                    jstr(d, "InterfaceType"),
                    d.get("Size").and_then(|s| s.as_u64()).map(size).unwrap_or_default(),
                    jstr(d, "Partitions"),
                    jstr(d, "Status"),
                ]
            })
            .collect()
    });
    table_from(&["Disk", "Model", "Interface", "Size", "Partitions", "Status"], rows, "Could not query physical disks")
}

pub fn services() -> Table {
    let rows = ps_rows(
        "Get-CimInstance Win32_Service | Select-Object Name,DisplayName,State,StartMode,StartName | ConvertTo-Json -Compress",
        &["Name", "DisplayName", "State", "StartMode", "StartName"],
    );
    table_from(&["Service", "Display name", "Status", "Startup", "Account"], rows, "Could not query services")
}

pub fn events() -> Table {
    let rows = ps_rows(
        r#"Get-WinEvent -FilterHashtable @{LogName='System','Application'; Level=1,2,3} -MaxEvents 200 | ForEach-Object { [pscustomobject]@{ Time=$_.TimeCreated.ToString('yyyy-MM-dd HH:mm:ss'); Level="$($_.LevelDisplayName)"; Log=$_.LogName; Source=$_.ProviderName; Id="$($_.Id)"; Message=("$($_.Message)" -split "`r?`n")[0] } } | ConvertTo-Json -Compress"#,
        &["Time", "Level", "Log", "Source", "Id", "Message"],
    );
    let mut t = table_from(&["Time", "Level", "Log", "Source", "Event ID", "Message"], rows, "Could not read the event log");
    t.rows.sort_by(|a, b| b[0].cmp(&a[0]));
    t.note.get_or_insert_with(|| "Latest critical, error and warning events from the System and Application logs".into());
    t
}

pub fn tasks() -> Table {
    let rows = ps_rows(
        r#"Get-ScheduledTask | ForEach-Object { [pscustomobject]@{ Name=$_.TaskName; Folder=$_.TaskPath; State="$($_.State)"; Trigger=(($_.Triggers | ForEach-Object { ($_.CimClass.CimClassName -replace 'MSFT_Task','' -replace 'Trigger','') }) -join ', '); Author=$_.Author } } | ConvertTo-Json -Compress"#,
        &["Name", "Folder", "State", "Trigger", "Author"],
    );
    let mut t = table_from(&["Task", "Folder", "Status", "Triggers", "Author"], rows, "Could not query the Task Scheduler");
    t.rows.sort_by(|a, b| a[1].cmp(&b[1]).then(a[0].cmp(&b[0])));
    t
}

const HIVES: &[(&str, winreg::HKEY)] = &[
    ("HKEY_LOCAL_MACHINE", HKEY_LOCAL_MACHINE),
    ("HKEY_CURRENT_USER", HKEY_CURRENT_USER),
    ("HKEY_CLASSES_ROOT", HKEY_CLASSES_ROOT),
    ("HKEY_USERS", HKEY_USERS),
    ("HKEY_CURRENT_CONFIG", HKEY_CURRENT_CONFIG),
];

/// One level of the registry, read only.
pub fn tree(path: &str) -> Result<TreeLevel, String> {
    let segs = safe_segments(path)?;
    let mut level = TreeLevel { path: segs.join("/"), ..Default::default() };
    let Some(hive) = segs.first() else {
        level.keys = HIVES.iter().map(|h| h.0.to_string()).collect();
        level.note = Some("Read-only view of the Windows registry".into());
        return Ok(level);
    };
    let root = HIVES.iter().find(|h| h.0.eq_ignore_ascii_case(hive)).ok_or("unknown hive")?.1;
    let sub = segs[1..].join("\\");
    let key = RegKey::predef(root)
        .open_subkey_with_flags(&sub, KEY_READ | KEY_WOW64_64KEY)
        .map_err(|e| format!("cannot open key: {e}"))?;
    level.keys = key.enum_keys().flatten().take(5000).collect();
    level.keys.sort_by_key(|k| k.to_lowercase());
    for (name, value) in key.enum_values().flatten().take(2000) {
        let kind = format!("{:?}", value.vtype);
        let data = match value.vtype {
            REG_DWORD => key.get_value::<u32, _>(&name).map(|v| format!("0x{v:08x} ({v})")).unwrap_or_default(),
            REG_QWORD => key.get_value::<u64, _>(&name).map(|v| format!("0x{v:016x} ({v})")).unwrap_or_default(),
            REG_SZ | REG_EXPAND_SZ => key.get_value::<String, _>(&name).unwrap_or_default(),
            REG_MULTI_SZ => key.get_value::<Vec<String>, _>(&name).map(|v| v.join(" | ")).unwrap_or_default(),
            _ => value.bytes.iter().take(64).map(|b| format!("{b:02x}")).collect::<Vec<_>>().join(" "),
        };
        let data: String = data.chars().take(400).collect();
        level.values.push((if name.is_empty() { "(Default)".into() } else { name }, kind, data));
    }
    Ok(level)
}

pub fn tree_label() -> &'static str {
    "Windows Registry"
}

fn service_start(name: &str) -> Option<u32> {
    hklm(&format!(r"SYSTEM\CurrentControlSet\Services\{name}")).and_then(|k| d(&k, "Start"))
}

fn start_text(v: Option<u32>) -> &'static str {
    match v {
        Some(2) => "automatic",
        Some(3) => "manual",
        Some(4) => "disabled",
        Some(_) => "boot/system",
        None => "not installed",
    }
}

pub fn remote() -> Vec<SecurityItem> {
    let mut items = Vec::new();
    let rdp_on = hklm(r"SYSTEM\CurrentControlSet\Control\Terminal Server").and_then(|k| d(&k, "fDenyTSConnections")) == Some(0);
    let nla = hklm(r"SYSTEM\CurrentControlSet\Control\Terminal Server\WinStations\RDP-Tcp").and_then(|k| d(&k, "UserAuthentication"));
    items.push(if rdp_on {
        SecurityItem::new(
            "rdp",
            "Remote Desktop",
            "on",
            format!(
                "Accepting connections{}{}",
                if nla == Some(1) { ", NLA required" } else { ", NLA off" },
                if port_open(3389) { " · port 3389 listening" } else { "" }
            ),
        )
    } else {
        SecurityItem::new("rdp", "Remote Desktop", "off", "Incoming connections not allowed")
    });
    let ra = hklm(r"SYSTEM\CurrentControlSet\Control\Remote Assistance").and_then(|k| d(&k, "fAllowToGetHelp"));
    items.push(SecurityItem::new(
        "assist",
        "Remote Assistance",
        if ra == Some(1) { "on" } else { "off" },
        if ra == Some(1) { "Invitations allowed" } else { "Invitations not allowed" },
    ));
    let ssh = port_open(22);
    let sshd = service_start("sshd");
    items.push(SecurityItem::new(
        "ssh",
        "SSH server",
        if ssh { "on" } else { "off" },
        format!("OpenSSH service {}{}", start_text(sshd), if ssh { " · port 22 listening" } else { "" }),
    ));
    let winrm = port_open(5985) || port_open(5986);
    items.push(SecurityItem::new(
        "winrm",
        "Windows Remote Management",
        if winrm { "on" } else { "off" },
        format!("Service {}{}", start_text(service_start("WinRM")), if winrm { " · listening" } else { "" }),
    ));
    let vnc = port_open(5900);
    items.push(SecurityItem::new("vnc", "VNC", if vnc { "on" } else { "off" }, if vnc { "Port 5900 listening" } else { "No VNC server listening" }));
    items
}

pub fn protection() -> Vec<SecurityItem> {
    let mut items = Vec::new();
    let policy = hklm(r"SOFTWARE\Policies\Microsoft\Windows NT\SystemRestore").and_then(|k| d(&k, "DisableSR"));
    let interval = hklm(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\SystemRestore").and_then(|k| d(&k, "RPSessionInterval"));
    let enabled = policy != Some(1) && interval.unwrap_or(0) > 0;
    items.push(SecurityItem::new(
        "restore",
        "System Restore",
        if enabled { "on" } else { "off" },
        if policy == Some(1) {
            "Disabled by policy"
        } else if enabled {
            "Protection on for the system drive"
        } else {
            "Protection off"
        },
    ));
    let points = powershell_json(
        "Get-ComputerRestorePoint | Select-Object Description,@{n='When';e={$_.ConvertToDateTime($_.CreationTime).ToString('yyyy-MM-dd HH:mm')}} | ConvertTo-Json -Compress",
        PS_SLOW,
    )
    .and_then(|v| v.as_array().cloned())
    .unwrap_or_default();
    items.push(match points.last() {
        Some(last) => SecurityItem::new(
            "points",
            "Restore points",
            "on",
            format!("{} available · latest {} ({})", points.len(), jstr(last, "When"), jstr(last, "Description")),
        ),
        None if enabled => SecurityItem::new("points", "Restore points", "partial", "None visible (listing them needs administrator rights)"),
        None => SecurityItem::new("points", "Restore points", "off", "No restore points"),
    });
    let vss = service_start("VSS");
    items.push(SecurityItem::new("vss", "Volume Shadow Copy", if vss == Some(4) { "off" } else { "on" }, format!("Service {}", start_text(vss))));
    let fh = service_start("fhsvc");
    items.push(SecurityItem::new(
        "filehistory",
        "File History",
        if fh.is_some() && fh != Some(4) { "info" } else { "off" },
        format!("Service {}", start_text(fh)),
    ));
    let winre = std::path::Path::new(r"C:\Recovery").exists();
    items.push(SecurityItem::new(
        "recovery",
        "Recovery environment",
        if winre { "on" } else { "unknown" },
        if winre { "Recovery partition files present" } else { "Not found on the system drive" },
    ));
    items
}
