# PELORUS System Properties

Rust + Tauri 2 + Vanilla JavaScript / Vite. Turkish, dark/light dashboard for the user's own Windows-based operating system (PELORUS OS) and Windows 10/11.

## Windows 10/11

Install Node.js LTS, Rust stable (rustup), Microsoft C++ Build Tools (Desktop development with C++) and WebView2 Runtime. In PowerShell, from this folder:

```powershell
npm install
npm run tauri dev
```

Browser-only demo: `npm run dev`, then open http://127.0.0.1:5173.

Build executable: `npm run tauri build` (installer bundling disabled; executable in src-tauri/target/release).

## Scope

Rust sysinfo provides CPU usage, memory, uptime, host, OS, disk capacity and network interface names. Browser mode uses labeled demo data. GPU, Windows security, installed software, device manager, recovery and administrative tools are placeholders; no privileged changes are performed. PELORUS OS toggle is a design preview, not a connected native provider. The historical chart initially contains sample data; on native connection it is reset. Disk gauge measures capacity occupancy, not I/O activity. No administrator privileges required. JSON export includes source label. This is a prototype, not a security audit tool.

## Next steps

Implement separate Windows and PELORUS provider interfaces. Windows: WMI/CIM, SetupAPI, Win32 and security APIs with explicit permissions. PELORUS: native system service IPC. Add real GPU/network metrics and tested administrative commands.

## Validation

JavaScript syntax and JSON configuration checked in development environment. Native compilation and Windows runtime testing were not performed (Rust toolchain unavailable).

## Modules

- Sistem Özeti — general status, version and basic info
- Donanım — system components and inventory
- Yazılım — installed software and licenses
- Aygıt Yöneticisi — devices, drivers and status
- Sistem Koruması — security and integrity
- Performans — resource usage and graphs
- Gelişmiş Ayarlar — system, user and environment
- Başlangıç ve Kurtarma — boot and recovery
- Ağ — connections, IP and traffic
- Araçlar — management and system tools
