//! Per-OS providers. Each one only uses what ships with the operating system
//! (system files, the registry, built-in commands). When something cannot be
//! read without extra rights or tools, the item is reported as "unknown"
//! instead of failing.

use serde::Serialize;

#[cfg(target_os = "linux")]
mod linux;
#[cfg(target_os = "macos")]
mod macos;
#[cfg(windows)]
mod windows;

#[cfg(target_os = "linux")]
pub use linux::*;
#[cfg(target_os = "macos")]
pub use macos::*;
#[cfg(windows)]
pub use windows::*;

#[cfg(target_os = "linux")]
mod linux_ext;
#[cfg(target_os = "macos")]
mod macos_ext;
#[cfg(windows)]
mod windows_ext;
#[cfg(target_os = "linux")]
pub use linux_ext::*;
#[cfg(target_os = "macos")]
pub use macos_ext::*;
#[cfg(windows)]
pub use windows_ext::*;

/// One row of the security overview.
#[derive(Serialize, Clone, Debug)]
pub struct SecurityItem {
    pub id: &'static str,
    pub label: String,
    /// "on", "off", "partial", "info" or "unknown".
    pub state: &'static str,
    pub detail: String,
}

impl SecurityItem {
    pub fn new(id: &'static str, label: &str, state: &'static str, detail: impl Into<String>) -> Self {
        Self { id, label: label.into(), state, detail: detail.into() }
    }
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct App {
    pub name: String,
    pub version: String,
    pub publisher: String,
    pub source: String,
}

#[derive(Serialize, Clone, Debug, Default)]
pub struct Software {
    pub apps: Vec<App>,
    /// e.g. [("dpkg", 2143), ("flatpak", 12)]
    pub packages: Vec<(String, usize)>,
}

/// A native OS tool the Quick Access tiles can open.
#[derive(Serialize, Clone, Debug)]
pub struct Tool {
    pub id: &'static str,
    pub label: &'static str,
    pub icon: &'static str,
    pub available: bool,
}

/// Extra OS facts that sysinfo does not expose.
#[derive(Serialize, Clone, Debug, Default)]
pub struct OsExtra {
    /// Marketing name, e.g. "Windows 11 Pro".
    pub name: Option<String>,
    /// Feature/display version, e.g. "24H2" or "Sonoma".
    pub display_version: Option<String>,
    /// Full build string, e.g. "26100.2894".
    pub build: Option<String>,
    pub edition: Option<String>,
    /// Unix seconds.
    pub install_date: Option<u64>,
    /// Desktop session, e.g. "GNOME (wayland)".
    pub desktop: Option<String>,
    pub model: Option<String>,
}

/// Generic table shown by the list pages (devices, services, events ...).
#[derive(Serialize, Clone, Debug, Default)]
pub struct Table {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// Shown above the table, e.g. "Run as administrator to see all events".
    pub note: Option<String>,
}

impl Table {
    pub fn new(columns: &[&str]) -> Self {
        Self { columns: columns.iter().map(|c| c.to_string()).collect(), rows: Vec::new(), note: None }
    }
    pub fn with_note(mut self, note: impl Into<String>) -> Self {
        self.note = Some(note.into());
        self
    }
}

/// One level of a hierarchical settings store (registry, preferences, sysctl).
#[derive(Serialize, Clone, Debug, Default)]
pub struct TreeLevel {
    pub path: String,
    pub keys: Vec<String>,
    /// (name, type, data)
    pub values: Vec<(String, String, String)>,
    pub note: Option<String>,
}

/// Rejects relative path tricks in tree paths coming from the UI.
pub fn safe_segments(path: &str) -> Result<Vec<String>, String> {
    let segs: Vec<String> = path.split(['/', char::from(92)]).filter(|s| !s.is_empty()).map(str::to_string).collect();
    if segs.iter().any(|s| s == ".." || s == "." || s.contains(char::from(0))) {
        return Err("invalid path".into());
    }
    Ok(segs)
}

/// Local groups with members (members only where the OS exposes them).
pub fn groups() -> Table {
    let mut t = Table::new(&["Group", "ID", "Members"]);
    #[cfg(unix)]
    if let Ok(text) = std::fs::read_to_string("/etc/group") {
        for line in text.lines().filter(|l| !l.starts_with('#')) {
            let f: Vec<&str> = line.split(':').collect();
            if f.len() >= 4 && !f[0].starts_with('_') {
                t.rows.push(vec![f[0].into(), f[2].into(), f[3].replace(',', ", ")]);
            }
        }
        if !t.rows.is_empty() {
            return t;
        }
    }
    if let Ok(groups) = sysinfo::Groups::new_with_refreshed_list() {
        for g in groups.iter() {
            t.rows.push(vec![g.name().to_string(), g.id().to_string(), String::new()]);
        }
    }
    t.rows.sort_by(|a, b| a[0].to_lowercase().cmp(&b[0].to_lowercase()));
    // Windows has no numeric group IDs; drop the column instead of showing zeros.
    if t.rows.iter().all(|r| r[1] == "0") {
        t.columns.remove(1);
        t.rows.iter_mut().for_each(|r| {
            r.remove(1);
        });
    }
    t
}

/// Environment of this process; values of secret-looking variables are masked.
pub fn environment() -> Table {
    let mut t = Table::new(&["Variable", "Value"]);
    let secret = ["KEY", "TOKEN", "SECRET", "PASSWORD", "PASSWD", "CREDENTIAL", "AUTH"];
    let mut vars: Vec<(String, String)> = std::env::vars().collect();
    vars.sort_by_key(|a| a.0.to_lowercase());
    for (k, v) in vars {
        let masked = if secret.iter().any(|s| k.to_uppercase().contains(s)) { "••••••••".to_string() } else { v };
        t.rows.push(vec![k, masked]);
    }
    t
}

pub fn sort_apps(apps: &mut Vec<App>) {
    apps.sort_by_key(|a| a.name.to_lowercase());
    apps.dedup_by(|a, b| a.name.eq_ignore_ascii_case(&b.name) && a.version == b.version);
}

// Fallbacks for platforms without a dedicated provider (e.g. the BSDs).
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
mod fallback {
    use super::*;
    pub fn os_extra() -> OsExtra { OsExtra::default() }
    pub fn security() -> Vec<SecurityItem> { Vec::new() }
    pub fn software() -> Software { Software::default() }
    pub fn tools() -> Vec<Tool> { Vec::new() }
    pub fn open_tool(_id: &str) -> Result<(), String> { Err("not supported on this platform".into()) }
    pub fn reveal(_path: &std::path::Path) -> Result<(), String> { Err("not supported on this platform".into()) }
    fn none() -> Table { Table::new(&["Name"]).with_note("Not supported on this platform") }
    pub fn devices() -> Table { none() }
    pub fn physical_disks() -> Table { none() }
    pub fn services() -> Table { none() }
    pub fn events() -> Table { none() }
    pub fn tasks() -> Table { none() }
    pub fn tree(_p: &str) -> Result<TreeLevel, String> { Err("not supported on this platform".into()) }
    pub fn tree_label() -> &'static str { "Settings store" }
    pub fn remote() -> Vec<SecurityItem> { Vec::new() }
    pub fn protection() -> Vec<SecurityItem> { Vec::new() }
}
#[cfg(not(any(windows, target_os = "macos", target_os = "linux")))]
pub use fallback::*;
