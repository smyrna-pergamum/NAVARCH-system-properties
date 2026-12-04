<div align="center">

<img src="assets/icon.svg" width="96" alt="NAVARCH logo">

# NAVARCH System Properties

**A modern, glass-style system information dashboard for Windows, macOS and Linux.**

Hardware, software, performance, devices, disks, services, users, events, scheduled tasks,
the registry, remote access and system protection — in one fast, read-only app.

[![CI](https://github.com/smyrna-pergamum/NAVARCH-system-properties/actions/workflows/ci.yml/badge.svg)](https://github.com/smyrna-pergamum/NAVARCH-system-properties/actions/workflows/ci.yml)
[![Release](https://github.com/smyrna-pergamum/NAVARCH-system-properties/actions/workflows/release.yml/badge.svg)](https://github.com/smyrna-pergamum/NAVARCH-system-properties/releases)
![Platforms](https://img.shields.io/badge/platforms-Windows%20%7C%20macOS%20%7C%20Linux-2fb8ff)
![License](https://img.shields.io/badge/license-MIT-22d67e)

![NAVARCH System Properties – overview](docs/screenshots/overview.webp)

</div>

## Features

- **16 pages** in one window: System Properties, Hardware, Software, System Settings, Security Center, Performance, Device Manager, Disk Management, Services, Users & Groups, Event Viewer, Task Scheduler, Registry, Remote Access, System Protection and Advanced Tools.
- **Live gauges and charts** for CPU, memory, disk, GPU and network, with per-core usage and temperature sensors.
- **Security overview** with a protection score: firewall, antivirus, Secure Boot, disk encryption, UAC / SIP / Gatekeeper / SELinux / AppArmor and more, depending on the platform.
- **Native lists** of devices, services, recent error events and scheduled tasks, each with filtering and sortable columns.
- **Read-only settings browser**: the Windows registry, macOS preference domains, or Linux kernel parameters (`/proc/sys`).
- **Quick Access** tiles that open the operating system's own tools (Task Manager, Device Manager, Disk Utility, System Monitor …).
- **JSON report export** from the UI or the command line, handy for support requests.
- **Glass UI** in dark and light themes, a custom title bar, global search (`Ctrl+F`) and a notification bell for issues such as a full disk or a disabled firewall.
- **Small and private**: a native Rust backend, no telemetry, nothing leaves your computer.

## Screenshots

> The screenshots use the built-in demo data, so they show no real machine.

| System Properties (light) | Hardware |
|---|---|
| ![Overview, light theme](docs/screenshots/overview-light.webp) | ![Hardware](docs/screenshots/hardware.webp) |

| Performance | Security Center |
|---|---|
| ![Performance](docs/screenshots/performance.webp) | ![Security Center](docs/screenshots/security.webp) |

| Software | System Settings |
|---|---|
| ![Software](docs/screenshots/software.webp) | ![System Settings](docs/screenshots/settings.webp) |

| Device Manager | Disk Management |
|---|---|
| ![Device Manager](docs/screenshots/devices.webp) | ![Disk Management](docs/screenshots/disks.webp) |

| Services | Users & Groups |
|---|---|
| ![Services](docs/screenshots/services.webp) | ![Users & Groups](docs/screenshots/users.webp) |

| Event Viewer | Task Scheduler |
|---|---|
| ![Event Viewer](docs/screenshots/events.webp) | ![Task Scheduler](docs/screenshots/tasks.webp) |

| Registry | Remote Access |
|---|---|
| ![Registry](docs/screenshots/registry.webp) | ![Remote Access](docs/screenshots/remote.webp) |

| System Protection | Advanced Tools |
|---|---|
| ![System Protection](docs/screenshots/protection.webp) | ![Advanced Tools](docs/screenshots/tools.webp) |

| Performance (light) | Security Center (light) |
|---|---|
| ![Performance, light theme](docs/screenshots/performance-light.webp) | ![Security Center, light theme](docs/screenshots/security-light.webp) |

## Download

Get the installer for your system from the [Releases](https://github.com/smyrna-pergamum/NAVARCH-system-properties/releases) page:

| Platform | File |
|---|---|
| Windows 10/11 (x64) | `.msi` or `-setup.exe` |
| macOS (Apple Silicon / Intel) | `.dmg` |
| Linux (x64) | `.AppImage`, `.deb` or `.rpm` |

The builds are not code-signed yet. On Windows, SmartScreen may ask you to confirm ("More info" → "Run anyway"). On macOS, right-click the app and choose **Open** the first time.

On Linux the app needs WebKitGTK 4.1, which the `.deb` and `.rpm` packages install automatically.

## Platform support

The app only uses what the operating system already ships with. If a value needs extra rights or a tool that is missing, the app shows it as *Unknown* instead of failing.

| Page | Windows | macOS | Linux |
|---|---|---|---|
| Hardware, performance, disks, network, sensors | `sysinfo` | `sysinfo` | `sysinfo` |
| Software | Registry uninstall keys | App bundles in `/Applications` | `.desktop` files, dpkg / rpm / pacman / flatpak / snap counts |
| Security Center | Registry + Windows Security Center | `socketfilterfw`, `fdesetup`, `csrutil`, `spctl` | ufw / firewalld, SELinux / AppArmor, EFI vars, dm-crypt |
| Device Manager | `Win32_PnPEntity` | `system_profiler` | `/sys/bus/pci`, `/sys/bus/usb`, `lspci` if installed |
| Disk Management | `Win32_DiskDrive` | `diskutil` | `/sys/block` |
| Services | `Win32_Service` | `launchctl` | `systemctl` |
| Event Viewer | System and Application logs | Unified log (`log show`) | systemd journal |
| Task Scheduler | Task Scheduler library | LaunchAgents / LaunchDaemons | systemd timers and cron |
| Registry | Windows registry | Preference domains | Kernel parameters (`/proc/sys`) |
| Remote Access | RDP, Remote Assistance, SSH, WinRM, VNC | Remote Login, Screen Sharing, Remote Management | SSH, RDP, VNC, desktop sharing |
| System Protection | System Restore, restore points, VSS, File History | Time Machine, APFS snapshots | Timeshift, Snapper, btrfs / zfs, backup tools |

Some details need more rights: Windows only lists restore points and BitLocker state for administrators, and a Linux user must be in the `systemd-journal` or `adm` group to read the full system journal.

## Privacy and safety

- **Read-only.** NAVARCH never changes a setting, stops a service or ends a process.
- **No telemetry.** The only network access is an optional internet check (one TCP handshake to `1.1.1.1:443`, at most every 30 seconds). You can turn it off in **System Settings**.
- **Secrets stay hidden.** Environment variables whose names look like keys, tokens or passwords are masked.
- Quick Access only opens a fixed list of the operating system's own tools.

## Command line

The same binary can write reports without opening a window:

```powershell
navarch-system-properties --report report.json
```

```powershell
navarch-system-properties --dump services
```

`--dump` accepts `security`, `remote`, `protection`, `software`, `users`, `tools`, `devices`, `disks`, `services`, `events`, `tasks`, `groups` and `tree <path>`.

## Build from source

You need [Node.js](https://nodejs.org) 20 or newer, [Rust](https://rustup.rs) (stable) and the [Tauri prerequisites](https://tauri.app/start/prerequisites/) for your system:

- **Windows:** Microsoft C++ Build Tools and the WebView2 runtime (already part of Windows 11).
- **macOS:** Xcode Command Line Tools (`xcode-select --install`).
- **Linux (Debian/Ubuntu):** `sudo apt install libwebkit2gtk-4.1-dev libappindicator3-dev librsvg2-dev patchelf build-essential libssl-dev libxdo-dev`

Then:

```powershell
npm install
```

```powershell
npm run app
```

`npm run app` starts the desktop app in development mode. `npm run bundle` builds the installers into `src-tauri/target/release/bundle/`.

`npm run dev` opens the UI alone in a browser at http://127.0.0.1:5173 with demo data. The README screenshots come from that mode (`npm run screenshots`, needs Edge or Chrome).

### Project layout

```
src/                 UI (vanilla JavaScript + Vite)
  main.js            app shell, routing, live updates
  views.js           the 16 pages
  ui.js, art.js      components and SVG artwork
  demo.js            demo data for the browser preview
src-tauri/src/
  main.rs            Tauri commands and the command line
  sampler.rs         cross-platform data from sysinfo
  platform/          per-OS providers (windows, macos, linux)
```

### Releases

Pushing a tag such as `v0.2.0` runs the [release workflow](.github/workflows/release.yml), which builds Windows, macOS (Apple Silicon and Intel) and Linux packages and attaches them to a GitHub release.

## License

[MIT](LICENSE)
