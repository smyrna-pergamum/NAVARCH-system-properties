#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod platform;
mod sampler;
mod util;

use std::net::{SocketAddr, TcpStream};
use std::path::PathBuf;
use std::collections::HashMap;
use std::sync::mpsc;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use serde::Serialize;
use tauri::{Manager, State};

use platform::{SecurityItem, Software, Table, Tool, TreeLevel};
use sampler::{Live, ProcInfo, Sampler, StaticInfo, UserInfo};

type Job = Box<dyn FnOnce(&mut Sampler) + Send>;

/// Owns the `Sampler` on one dedicated thread. Some OS handles inside sysinfo
/// (COM on Windows, IOKit on macOS) must stay on the thread that created them.
#[derive(Clone)]
struct Worker(mpsc::Sender<Job>);

impl Worker {
    fn start() -> Result<Self, String> {
        let (tx, rx) = mpsc::channel::<Job>();
        let (ready_tx, ready_rx) = mpsc::channel::<Result<(), String>>();
        std::thread::Builder::new()
            .name("sampler".into())
            .spawn(move || match Sampler::new() {
                Ok(mut s) => {
                    let _ = ready_tx.send(Ok(()));
                    for job in rx {
                        job(&mut s);
                    }
                }
                Err(e) => {
                    let _ = ready_tx.send(Err(e));
                }
            })
            .map_err(|e| e.to_string())?;
        ready_rx.recv().map_err(|e| e.to_string())??;
        Ok(Self(tx))
    }

    /// Runs `f` on the sampler thread and waits for the result.
    fn call<T: Send + 'static>(&self, f: impl FnOnce(&mut Sampler) -> T + Send + 'static) -> Result<T, String> {
        let (tx, rx) = mpsc::channel();
        self.0
            .send(Box::new(move |s| {
                let _ = tx.send(f(s));
            }))
            .map_err(|_| "sampler stopped".to_string())?;
        rx.recv().map_err(|_| "sampler stopped".to_string())
    }
}

/// Shared app state. Every command does its work off the UI thread.
struct AppState {
    worker: Worker,
    tables: Arc<Mutex<HashMap<String, Table>>>,
    checks: Arc<Mutex<HashMap<String, Vec<SecurityItem>>>>,
    software: Arc<Mutex<Option<Software>>>,
    online: Arc<Mutex<Option<(Instant, bool)>>>,
    last_report: Arc<Mutex<Option<PathBuf>>>,
}

type CmdResult<T> = Result<T, String>;

async fn blocking<T: Send + 'static>(f: impl FnOnce() -> T + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(f).await.map_err(|e| e.to_string())
}

fn lock<T>(m: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    m.lock().unwrap_or_else(|poisoned| poisoned.into_inner())
}

#[tauri::command]
async fn get_static(state: State<'_, AppState>) -> CmdResult<StaticInfo> {
    let w = state.worker.clone();
    blocking(move || w.call(|s| s.static_info())).await?
}

#[tauri::command]
async fn get_live(state: State<'_, AppState>) -> CmdResult<Live> {
    let w = state.worker.clone();
    blocking(move || w.call(|s| s.sample())).await?
}

#[tauri::command]
async fn get_processes(state: State<'_, AppState>) -> CmdResult<Vec<ProcInfo>> {
    let w = state.worker.clone();
    blocking(move || w.call(|s| s.processes())).await?
}

#[tauri::command]
async fn get_software(state: State<'_, AppState>, force: bool) -> CmdResult<Software> {
    let cache = state.software.clone();
    blocking(move || {
        if !force {
            if let Some(v) = lock(&cache).clone() {
                return v;
            }
        }
        let v = platform::software();
        *lock(&cache) = Some(v.clone());
        v
    })
    .await
}

/// Table pages: devices, disks, services, events, tasks, groups, environment.
#[tauri::command]
async fn get_table(state: State<'_, AppState>, kind: String, force: bool) -> CmdResult<Table> {
    let cache = state.tables.clone();
    blocking(move || {
        if !force {
            if let Some(t) = lock(&cache).get(&kind).cloned() {
                return Ok(t);
            }
        }
        let t = match kind.as_str() {
            "devices" => platform::devices(),
            "disks" => platform::physical_disks(),
            "services" => platform::services(),
            "events" => platform::events(),
            "tasks" => platform::tasks(),
            "groups" => platform::groups(),
            "environment" => platform::environment(),
            _ => return Err(format!("unknown table {kind}")),
        };
        lock(&cache).insert(kind, t.clone());
        Ok(t)
    })
    .await?
}

/// Status checks: security, remote access, system protection.
#[tauri::command]
async fn get_checks(state: State<'_, AppState>, kind: String, force: bool) -> CmdResult<Vec<SecurityItem>> {
    let cache = state.checks.clone();
    blocking(move || {
        if !force {
            if let Some(v) = lock(&cache).get(&kind).cloned() {
                return Ok(v);
            }
        }
        let v = match kind.as_str() {
            "security" => platform::security(),
            "remote" => platform::remote(),
            "protection" => platform::protection(),
            _ => return Err(format!("unknown check {kind}")),
        };
        lock(&cache).insert(kind, v.clone());
        Ok(v)
    })
    .await?
}

/// One level of the registry / preferences / kernel parameter tree.
#[tauri::command]
async fn get_tree(path: String) -> CmdResult<TreeLevel> {
    blocking(move || platform::tree(&path)).await?
}

#[tauri::command]
async fn get_users() -> CmdResult<Vec<UserInfo>> {
    blocking(sampler::users).await
}

#[tauri::command]
fn get_tools() -> Vec<Tool> {
    platform::tools()
}

#[tauri::command]
async fn open_tool(id: String) -> CmdResult<()> {
    blocking(move || platform::open_tool(&id)).await?
}

/// Opens one of the project's fixed web pages in the default browser.
#[tauri::command]
async fn open_link(which: String) -> CmdResult<()> {
    const REPO: &str = "https://github.com/smyrna-pergamum/NAVARCH-system-properties";
    let url = match which.as_str() {
        "repo" => REPO.to_string(),
        "issues" => format!("{REPO}/issues"),
        _ => return Err("unknown link".into()),
    };
    blocking(move || {
        if cfg!(windows) {
            util::spawn_detached("cmd.exe", &["/C", "start", "", &url])
        } else if cfg!(target_os = "macos") {
            util::spawn_detached("open", &[&url])
        } else {
            util::spawn_detached("xdg-open", &[&url])
        }
    })
    .await?
}

/// Internet reachability: one TCP handshake to a public DNS resolver, cached for 30 s.
#[tauri::command]
async fn check_online(state: State<'_, AppState>) -> CmdResult<bool> {
    let cache = state.online.clone();
    blocking(move || {
        if let Some((at, ok)) = *lock(&cache) {
            if at.elapsed() < Duration::from_secs(30) {
                return ok;
            }
        }
        let targets: [SocketAddr; 2] = [([1, 1, 1, 1], 443).into(), ([8, 8, 8, 8], 53).into()];
        let ok = targets.iter().any(|t| TcpStream::connect_timeout(t, Duration::from_millis(1500)).is_ok());
        *lock(&cache) = Some((Instant::now(), ok));
        ok
    })
    .await
}

/// Writes the JSON report built by the UI to the Downloads folder.
#[tauri::command]
async fn save_report(app: tauri::AppHandle, state: State<'_, AppState>, contents: String) -> CmdResult<String> {
    if contents.len() > 32 * 1024 * 1024 {
        return Err("report is too large".into());
    }
    serde_json::from_str::<serde_json::Value>(&contents).map_err(|_| "report is not valid JSON".to_string())?;
    let dir = app
        .path()
        .download_dir()
        .or_else(|_| app.path().home_dir())
        .map_err(|e| e.to_string())?;
    let path = dir.join(format!("navarch-report-{}.json", util::now_secs()));
    std::fs::write(&path, contents).map_err(|e| e.to_string())?;
    *lock(&state.last_report) = Some(path.clone());
    Ok(path.display().to_string())
}

/// Shows the last saved report in the file manager. Only that file can be revealed.
#[tauri::command]
async fn reveal_report(state: State<'_, AppState>) -> CmdResult<()> {
    let path = lock(&state.last_report).clone().ok_or("no report saved yet")?;
    blocking(move || platform::reveal(&path)).await?
}

#[derive(Serialize)]
struct Report {
    generator: String,
    generated_at: u64,
    system: StaticInfo,
    live: Live,
    security: Vec<SecurityItem>,
    software: Software,
    users: Vec<UserInfo>,
    top_processes: Vec<ProcInfo>,
}

/// `navarch-system-properties --report <file>` writes a full JSON report without opening a window.
fn cli_report(path: &str) -> Result<(), String> {
    let mut s = Sampler::new()?;
    let _ = s.sample();
    std::thread::sleep(Duration::from_millis(800));
    let live = s.sample();
    let mut procs = s.processes();
    procs.truncate(25);
    let report = Report {
        generator: format!("NAVARCH System Properties {}", env!("CARGO_PKG_VERSION")),
        generated_at: util::now_secs(),
        system: s.static_info(),
        live,
        security: platform::security(),
        software: platform::software(),
        users: sampler::users(),
        top_processes: procs,
    };
    let json = serde_json::to_string_pretty(&report).map_err(|e| e.to_string())?;
    std::fs::write(path, json).map_err(|e| e.to_string())
}

fn main() {
    let args: Vec<String> = std::env::args().collect();
    // `--dump <section>` prints one section as JSON (handy for scripts and bug reports).
    if let Some(i) = args.iter().position(|a| a == "--dump") {
        let kind = args.get(i + 1).map(String::as_str).unwrap_or("");
        let value = match kind {
            "security" => serde_json::to_value(platform::security()),
            "remote" => serde_json::to_value(platform::remote()),
            "protection" => serde_json::to_value(platform::protection()),
            "software" => serde_json::to_value(platform::software()),
            "users" => serde_json::to_value(sampler::users()),
            "tools" => serde_json::to_value(platform::tools()),
            "devices" => serde_json::to_value(platform::devices()),
            "disks" => serde_json::to_value(platform::physical_disks()),
            "services" => serde_json::to_value(platform::services()),
            "events" => serde_json::to_value(platform::events()),
            "tasks" => serde_json::to_value(platform::tasks()),
            "groups" => serde_json::to_value(platform::groups()),
            "tree" => serde_json::to_value(platform::tree(args.get(i + 2).map(String::as_str).unwrap_or(""))),
            _ => {
                eprintln!("sections: security remote protection software users tools devices disks services events tasks groups tree [path]");
                std::process::exit(2);
            }
        };
        match value {
            Ok(v) => println!("{}", serde_json::to_string_pretty(&v).unwrap_or_default()),
            Err(e) => eprintln!("{e}"),
        }
        std::process::exit(0);
    }
    if let Some(i) = args.iter().position(|a| a == "--report") {
        let path = args.get(i + 1).map(String::as_str).unwrap_or("navarch-report.json");
        match cli_report(path) {
            Ok(()) => std::process::exit(0),
            Err(e) => {
                eprintln!("report failed: {e}");
                std::process::exit(1);
            }
        }
    }

    let worker = match Worker::start() {
        Ok(w) => w,
        Err(e) => {
            eprintln!("NAVARCH System Properties could not read system information: {e}");
            std::process::exit(1);
        }
    };

    tauri::Builder::default()
        .manage(AppState {
            worker,
            tables: Arc::new(Mutex::new(HashMap::new())),
            checks: Arc::new(Mutex::new(HashMap::new())),
            software: Arc::new(Mutex::new(None)),
            online: Arc::new(Mutex::new(None)),
            last_report: Arc::new(Mutex::new(None)),
        })
        .invoke_handler(tauri::generate_handler![
            get_static,
            get_live,
            get_processes,
            get_checks,
            get_table,
            get_tree,
            get_software,
            get_users,
            get_tools,
            open_tool,
            open_link,
            check_online,
            save_report,
            reveal_report
        ])
        .run(tauri::generate_context!())
        .expect("NAVARCH System Properties failed to start");
}
