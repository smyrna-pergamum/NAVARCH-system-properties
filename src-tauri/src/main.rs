#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
use std::sync::Mutex;
use sysinfo::{System, Disks, Networks};
use serde::Serialize;

#[derive(Serialize)]
struct Drive { name: String, total: u64, used: u64 }

#[derive(Serialize)]
struct Snapshot {
    os: String,
    host: String,
    kernel: String,
    arch: String,
    uptime: u64,
    cpu: f32,
    cpu_name: String,
    cores: usize,
    ram_total: u64,
    ram_used: u64,
    disks: Vec<Drive>,
    networks: Vec<String>,
}

#[tauri::command]
fn snapshot(state: tauri::State<'_, Mutex<System>>) -> Result<Snapshot, String> {
    let mut s = state.lock().map_err(|e| e.to_string())?;
    s.refresh_cpu_all();
    s.refresh_memory();
    let disks = Disks::new_with_refreshed_list();
    let networks = Networks::new_with_refreshed_list();
    Ok(Snapshot {
        os: System::long_os_version().unwrap_or_default(),
        host: System::host_name().unwrap_or_default(),
        kernel: System::kernel_version().unwrap_or_default(),
        arch: std::env::consts::ARCH.into(),
        uptime: System::uptime(),
        cpu: s.global_cpu_usage(),
        cpu_name: s.cpus().first().map(|c| c.brand().to_string()).unwrap_or_default(),
        cores: s.cpus().len(),
        ram_total: s.total_memory(),
        ram_used: s.used_memory(),
        disks: disks.iter().map(|d| Drive { name: d.mount_point().display().to_string(), total: d.total_space(), used: d.total_space().saturating_sub(d.available_space()) }).collect(),
        networks: networks.iter().map(|(n, _)| n.clone()).collect(),
    })
}

fn main() {
    tauri::Builder::default()
        .manage(Mutex::new(System::new_all()))
        .invoke_handler(tauri::generate_handler![snapshot])
        .run(tauri::generate_context!())
        .expect("System Properties startup failed");
}
