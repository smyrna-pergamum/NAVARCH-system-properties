//! Cross-platform data collection on top of `sysinfo`.

use serde::Serialize;
use std::collections::HashMap;
use std::time::Instant;
use sysinfo::{
    Components, CpuRefreshKind, DiskKind, DiskRefreshKind, Disks, Gpus, InterfaceOperationalState, MemoryRefreshKind,
    Motherboard, Networks, Product, ProcessRefreshKind, ProcessesToUpdate, RefreshKind, System, UpdateKind, Users,
};

use crate::platform::{self, OsExtra};
use crate::util;

#[derive(Serialize, Clone)]
pub struct CpuInfo {
    pub brand: String,
    pub vendor: String,
    pub physical_cores: Option<usize>,
    pub logical_cores: usize,
    pub frequency_mhz: u64,
}

#[derive(Serialize, Clone)]
pub struct GpuInfo {
    pub vendor: String,
    pub model: String,
    pub vram_total: Option<u64>,
}

#[derive(Serialize, Clone)]
pub struct StaticInfo {
    pub app_version: String,
    pub platform: &'static str,
    pub os_name: String,
    pub os_version: String,
    pub display_version: Option<String>,
    pub build: Option<String>,
    pub edition: Option<String>,
    pub kernel: String,
    pub arch: String,
    pub hostname: String,
    pub username: String,
    pub distro_id: String,
    pub desktop: Option<String>,
    pub install_date: Option<u64>,
    pub boot_time: u64,
    pub cpu: CpuInfo,
    pub memory_total: u64,
    pub swap_total: u64,
    pub gpus: Vec<GpuInfo>,
    pub board_vendor: Option<String>,
    pub board_name: Option<String>,
    pub product_vendor: Option<String>,
    pub product_name: Option<String>,
    pub model: Option<String>,
    pub tree_label: &'static str,
}

#[derive(Serialize, Clone)]
pub struct GpuLive {
    pub model: String,
    pub usage: Option<f32>,
    pub mem_used: Option<u64>,
    pub mem_total: Option<u64>,
}

#[derive(Serialize, Clone)]
pub struct DiskLive {
    pub name: String,
    pub mount: String,
    pub fs: String,
    pub kind: &'static str,
    pub total: u64,
    pub available: u64,
    pub removable: bool,
    pub read_bps: f64,
    pub write_bps: f64,
}

#[derive(Serialize, Clone)]
pub struct NetLive {
    pub name: String,
    pub mac: String,
    pub ips: Vec<String>,
    pub up: bool,
    pub rx_bps: f64,
    pub tx_bps: f64,
    pub total_rx: u64,
    pub total_tx: u64,
    pub mtu: u64,
    pub link_mbps: Option<u64>,
}

#[derive(Serialize, Clone)]
pub struct TempLive {
    pub label: String,
    pub temp: Option<f32>,
    pub max: Option<f32>,
    pub critical: Option<f32>,
}

#[derive(Serialize, Clone)]
pub struct Live {
    pub ts: u64,
    pub uptime: u64,
    pub cpu_usage: f32,
    pub cpu_cores: Vec<f32>,
    pub cpu_mhz: u64,
    pub mem_total: u64,
    pub mem_used: u64,
    pub mem_available: u64,
    pub swap_total: u64,
    pub swap_used: u64,
    pub gpus: Vec<GpuLive>,
    pub disks: Vec<DiskLive>,
    pub disk_read_bps: f64,
    pub disk_write_bps: f64,
    pub net_rx_bps: f64,
    pub net_tx_bps: f64,
    pub interfaces: Vec<NetLive>,
    pub temps: Vec<TempLive>,
    pub load_avg: Option<[f64; 3]>,
    pub process_count: usize,
}

#[derive(Serialize, Clone)]
pub struct ProcInfo {
    pub pid: u32,
    pub name: String,
    pub cpu: f32,
    pub memory: u64,
    pub read_bps: f64,
    pub write_bps: f64,
    pub user: String,
    pub status: String,
    pub exe: String,
}

#[derive(Serialize, Clone)]
pub struct UserInfo {
    pub name: String,
    pub id: String,
    pub groups: Vec<String>,
    pub current: bool,
}

pub struct Sampler {
    sys: System,
    networks: Networks,
    disks: Disks,
    components: Option<Components>,
    gpus: Option<Gpus>,
    users: HashMap<String, String>,
    last: Instant,
    tick: u64,
    processes: Vec<ProcInfo>,
    extra: OsExtra,
}

fn disk_kind(k: DiskKind) -> &'static str {
    match k {
        DiskKind::SSD => "SSD",
        DiskKind::HDD => "HDD",
        _ => "Drive",
    }
}

impl Sampler {
    pub fn new() -> Result<Self, String> {
        let kind = RefreshKind::nothing()
            .with_cpu(CpuRefreshKind::everything())
            .with_memory(MemoryRefreshKind::everything());
        let sys = System::new_with_specifics(kind).map_err(|e| e.to_string())?;
        let networks = Networks::new_with_refreshed_list().map_err(|e| e.to_string())?;
        let disks = Disks::new_with_refreshed_list_specifics(DiskRefreshKind::everything()).map_err(|e| e.to_string())?;
        let users = Users::new_with_refreshed_list()
            .map(|u| u.iter().map(|u| (u.id().to_string(), u.name().to_string())).collect())
            .unwrap_or_default();
        let mut s = Self {
            sys,
            networks,
            disks,
            components: Components::new_with_refreshed_list().ok(),
            gpus: Gpus::new_with_refreshed_list().ok(),
            users,
            last: Instant::now(),
            tick: 0,
            processes: Vec::new(),
            extra: platform::os_extra(),
        };
        s.refresh_processes();
        Ok(s)
    }

    fn refresh_processes(&mut self) {
        self.sys.refresh_processes_specifics(
            ProcessesToUpdate::All,
            true,
            ProcessRefreshKind::nothing()
                .with_cpu()
                .with_memory()
                .with_disk_usage()
                .with_user(UpdateKind::OnlyIfNotSet)
                .with_exe(UpdateKind::OnlyIfNotSet),
        );
    }

    pub fn static_info(&self) -> StaticInfo {
        let cpus = self.sys.cpus();
        let first = cpus.first();
        let board = Motherboard::new().ok();
        let clean = |v: Option<String>| {
            v.map(|s| s.trim().to_string())
                .filter(|s| !s.is_empty() && !s.eq_ignore_ascii_case("To be filled by O.E.M.") && s != "Default string")
        };
        let gpus = self
            .gpus
            .as_ref()
            .map(|g| {
                g.iter()
                    .map(|g| GpuInfo {
                        vendor: g.vendor().unwrap_or_default().to_string(),
                        model: g.model().unwrap_or("Unknown GPU").to_string(),
                        vram_total: g.total_memory(),
                    })
                    .fold(Vec::<GpuInfo>::new(), |mut acc, g| {
                        // The same adapter can be reported twice (e.g. by two drivers).
                        if !acc.iter().any(|a| a.model == g.model && a.vram_total == g.vram_total) {
                            acc.push(g);
                        }
                        acc
                    })
            })
            .unwrap_or_default();
        let platform = if cfg!(windows) {
            "windows"
        } else if cfg!(target_os = "macos") {
            "macos"
        } else if cfg!(target_os = "linux") {
            "linux"
        } else {
            "other"
        };
        StaticInfo {
            app_version: env!("CARGO_PKG_VERSION").to_string(),
            platform,
            os_name: self.extra.name.clone().or_else(|| System::long_os_version().ok()).unwrap_or_else(|| "Unknown OS".into()),
            os_version: System::os_version().unwrap_or_default(),
            display_version: self.extra.display_version.clone(),
            build: self.extra.build.clone(),
            edition: self.extra.edition.clone(),
            kernel: System::kernel_long_version().or_else(|_| System::kernel_version()).unwrap_or_default(),
            arch: System::cpu_arch(),
            hostname: System::host_name().unwrap_or_default(),
            username: util::current_user(),
            distro_id: System::distribution_id(),
            desktop: self.extra.desktop.clone(),
            install_date: self.extra.install_date,
            boot_time: System::boot_time().unwrap_or(0),
            cpu: CpuInfo {
                brand: first.map(|c| c.brand().trim().to_string()).unwrap_or_default(),
                vendor: first.map(|c| c.vendor_id().to_string()).unwrap_or_default(),
                physical_cores: System::physical_core_count().ok(),
                logical_cores: cpus.len(),
                frequency_mhz: first.map(|c| c.frequency()).unwrap_or(0),
            },
            memory_total: self.sys.total_memory(),
            swap_total: self.sys.total_swap(),
            gpus,
            board_vendor: clean(board.as_ref().and_then(|b| b.vendor_name())),
            board_name: clean(board.as_ref().and_then(|b| b.name())),
            product_vendor: clean(Product::vendor_name().ok()),
            product_name: clean(Product::name().ok()),
            model: self.extra.model.clone(),
            tree_label: platform::tree_label(),
        }
    }

    pub fn sample(&mut self) -> Live {
        let now = Instant::now();
        let dt = now.duration_since(self.last).as_secs_f64().max(0.05);
        self.last = now;
        self.tick += 1;

        self.sys.refresh_cpu_all();
        self.sys.refresh_memory();
        self.refresh_processes();
        self.networks.refresh(true);
        self.disks.refresh_specifics(true, DiskRefreshKind::everything());
        // Sensors and GPU counters are the slow part on some systems; refresh them less often.
        if self.tick % 3 == 1 {
            if let Some(c) = self.components.as_mut() {
                c.refresh(true);
            }
        }
        if let Some(g) = self.gpus.as_mut() {
            g.refresh(false);
        }

        let logical = self.sys.cpus().len().max(1) as f32;
        let mut procs: Vec<ProcInfo> = self
            .sys
            .processes()
            .values()
            .filter(|p| p.thread_kind().is_none())
            .map(|p| {
                let du = p.disk_usage();
                ProcInfo {
                    pid: p.pid().as_u32(),
                    name: p.name().to_string_lossy().into_owned(),
                    cpu: (p.cpu_usage() / logical).min(100.0),
                    memory: p.memory(),
                    read_bps: du.read_bytes as f64 / dt,
                    write_bps: du.written_bytes as f64 / dt,
                    user: p.user_id().and_then(|u| self.users.get(&u.to_string()).cloned()).unwrap_or_default(),
                    status: p.status().to_string(),
                    exe: p.exe().map(|e| e.display().to_string()).unwrap_or_default(),
                }
            })
            .collect();
        let process_count = procs.len();
        let proc_read: f64 = procs.iter().map(|p| p.read_bps).sum();
        let proc_write: f64 = procs.iter().map(|p| p.write_bps).sum();
        procs.sort_by(|a, b| b.cpu.total_cmp(&a.cpu).then(b.memory.cmp(&a.memory)));
        procs.truncate(400);
        self.processes = procs;

        let disks: Vec<DiskLive> = self
            .disks
            .iter()
            .filter(|d| d.total_space() > 0)
            .map(|d| {
                let u = d.usage();
                DiskLive {
                    name: d.name().to_string_lossy().into_owned(),
                    mount: d.mount_point().display().to_string(),
                    fs: d.file_system().to_string_lossy().into_owned(),
                    kind: disk_kind(d.kind()),
                    total: d.total_space(),
                    available: d.available_space(),
                    removable: d.is_removable(),
                    read_bps: u.read_bytes as f64 / dt,
                    write_bps: u.written_bytes as f64 / dt,
                }
            })
            .collect();
        let disk_read: f64 = disks.iter().map(|d| d.read_bps).sum();
        let disk_write: f64 = disks.iter().map(|d| d.write_bps).sum();
        // Per-disk I/O is not available everywhere; fall back to the per-process totals.
        let (disk_read_bps, disk_write_bps) =
            if disk_read + disk_write > 0.0 { (disk_read, disk_write) } else { (proc_read, proc_write) };

        let mut interfaces: Vec<NetLive> = self
            .networks
            .iter()
            .map(|(name, n)| {
                let mut nets: Vec<&sysinfo::IpNetwork> = n.ip_networks().iter().collect();
                // IPv4 first, link-local IPv6 last.
                nets.sort_by_key(|ip| match ip.addr {
                    std::net::IpAddr::V4(_) => 0,
                    std::net::IpAddr::V6(v6) if (v6.segments()[0] & 0xffc0) == 0xfe80 => 2,
                    std::net::IpAddr::V6(_) => 1,
                });
                let ips: Vec<String> = nets.iter().map(|ip| ip.addr.to_string()).collect();
                NetLive {
                    name: name.to_string_lossy().into_owned(),
                    mac: n.mac_address().to_string(),
                    up: matches!(n.operational_state(), InterfaceOperationalState::Up)
                        || (n.total_received() > 0 && !ips.is_empty()),
                    ips,
                    rx_bps: n.received() as f64 / dt,
                    tx_bps: n.transmitted() as f64 / dt,
                    total_rx: n.total_received(),
                    total_tx: n.total_transmitted(),
                    mtu: n.mtu(),
                    link_mbps: n.receive_link_speed().map(|b| b / 1_000_000).filter(|v| *v > 0),
                }
            })
            .collect();
        interfaces.sort_by_key(|i| std::cmp::Reverse(i.total_rx));
        let is_virtual = |n: &str| {
            let n = n.to_lowercase();
            n == "lo" || n.starts_with("loopback") || n.contains("pseudo")
        };
        let net_rx_bps = interfaces.iter().filter(|i| !is_virtual(&i.name)).map(|i| i.rx_bps).sum();
        let net_tx_bps = interfaces.iter().filter(|i| !is_virtual(&i.name)).map(|i| i.tx_bps).sum();

        let temps = self
            .components
            .as_ref()
            .map(|c| {
                c.iter()
                    .map(|c| TempLive { label: c.label().to_string(), temp: c.temperature(), max: c.max(), critical: c.critical() })
                    .filter(|t| t.temp.is_some_and(|v| v > 0.0 && v < 150.0))
                    .collect()
            })
            .unwrap_or_default();

        let gpus = self
            .gpus
            .as_ref()
            .map(|g| {
                g.iter()
                    .map(|g| GpuLive {
                        model: g.model().unwrap_or("GPU").to_string(),
                        usage: g.usage(),
                        mem_used: g.used_memory(),
                        mem_total: g.total_memory(),
                    })
                    .fold(Vec::<GpuLive>::new(), |mut acc, g| {
                        match acc.iter_mut().find(|a| a.model == g.model && a.mem_total == g.mem_total) {
                            Some(a) => {
                                if a.usage.is_none() || g.usage.unwrap_or(0.0) > a.usage.unwrap_or(0.0) {
                                    a.usage = g.usage.or(a.usage);
                                }
                            }
                            None => acc.push(g),
                        }
                        acc
                    })
            })
            .unwrap_or_default();

        let load_avg = if cfg!(windows) {
            None
        } else {
            System::load_average().ok().map(|l| [l.one, l.five, l.fifteen])
        };

        Live {
            ts: util::now_secs(),
            uptime: System::uptime().unwrap_or(0),
            cpu_usage: self.sys.global_cpu_usage(),
            cpu_cores: self.sys.cpus().iter().map(|c| c.usage()).collect(),
            cpu_mhz: self.sys.cpus().iter().map(|c| c.frequency()).max().unwrap_or(0),
            mem_total: self.sys.total_memory(),
            mem_used: self.sys.used_memory(),
            mem_available: self.sys.available_memory(),
            swap_total: self.sys.total_swap(),
            swap_used: self.sys.used_swap(),
            gpus,
            disks,
            disk_read_bps,
            disk_write_bps,
            net_rx_bps,
            net_tx_bps,
            interfaces,
            temps,
            load_avg,
            process_count,
        }
    }

    pub fn processes(&self) -> Vec<ProcInfo> {
        self.processes.clone()
    }
}

pub fn users() -> Vec<UserInfo> {
    let me = util::current_user();
    let Ok(list) = Users::new_with_refreshed_list() else { return Vec::new() };
    let mut out: Vec<UserInfo> = list
        .iter()
        .filter(|u| {
            // Hide service accounts on Unix (uid < 1000 except root, and macOS "_" accounts).
            if cfg!(unix) {
                let uid: u64 = u.id().to_string().parse().unwrap_or(0);
                let name = u.name();
                !name.starts_with('_') && (uid == 0 || (500..60000).contains(&uid))
            } else {
                true
            }
        })
        .map(|u| UserInfo {
            name: u.name().to_string(),
            id: u.id().to_string(),
            groups: {
                let mut g: Vec<String> = u.groups().iter().map(|g| g.name().to_string()).collect();
                g.sort();
                g
            },
            current: u.name().eq_ignore_ascii_case(&me),
        })
        .collect();
    out.sort_by(|a, b| b.current.cmp(&a.current).then(a.name.to_lowercase().cmp(&b.name.to_lowercase())));
    out
}
