# System Properties

Rust + Tauri 2 + Vanilla JavaScript / Vite. Dark/light dashboard for the user's own Windows-based operating system and Windows 10/11.

## Screenshots

| System Overview | Performance |
|---|---|
| ![System Overview](docs/screenshots/system-overview.png) | ![Performance](docs/screenshots/performance.png) |

| Hardware | Software |
|---|---|
| ![Hardware](docs/screenshots/hardware.png) | ![Software](docs/screenshots/software.png) |

| Device Manager | System Protection |
|---|---|
| ![Device Manager](docs/screenshots/devices.png) | ![System Protection](docs/screenshots/protection.png) |

| Advanced Settings | Startup and Recovery |
|---|---|
| ![Advanced Settings](docs/screenshots/advanced.png) | ![Startup and Recovery](docs/screenshots/startup.png) |

| Network | Tools |
|---|---|
| ![Network](docs/screenshots/network.png) | ![Tools](docs/screenshots/tools.png) |

## Windows 10/11

Install Node.js LTS, Rust stable (rustup), Microsoft C++ Build Tools (Desktop development with C++) and WebView2 Runtime. In PowerShell, from this folder:

```powershell
npm install
npm run tauri dev
```

Browser-only demo: `npm run dev`, then open http://127.0.0.1:5173.

Build executable: `npm run tauri build` (installer bundling disabled; executable in src-tauri/target/release).

## Scope

Rust sysinfo provides CPU usage, memory, uptime, host, OS, disk capacity and network interface names. Browser mode uses labeled demo data. GPU, Windows security, installed software, device manager, recovery and administrative tools are placeholders; no privileged changes are performed. The historical chart initially contains sample data; on native connection it is reset. Disk gauge measures capacity occupancy, not I/O activity. No administrator privileges required. JSON export includes source label. This is a prototype, not a security audit tool.

## Next steps

Implement separate Windows provider interfaces. Windows: WMI/CIM, SetupAPI, Win32 and security APIs with explicit permissions. Add real GPU/network metrics and tested administrative commands.

## Validation

JavaScript syntax and JSON configuration checked in development environment. Native compilation and Windows runtime testing were not performed (Rust toolchain unavailable).

## Modules

- System Overview — general status, version and basic info
- Hardware — system components and inventory
- Software — installed software and licenses
- Device Manager — devices, drivers and status
- System Protection — security and integrity
- Performance — resource usage and graphs
- Advanced Settings — system, user and environment
- Startup and Recovery — boot and recovery
- Network — connections, IP and traffic
- Tools — management and system tools
