# Architecture

iPort is a lightweight cross-platform desktop application built with **Tauri v2** (Rust backend + React/TypeScript frontend).

---

## System Overview

```mermaid
flowchart TB
    subgraph UI["Frontend (React 19 + TypeScript + Vite)"]
        TopBar["TopBar\n(Search, Filter Chips, Theme)"]
        Table["PortTable\n(TanStack Table, Keyboard Nav)"]
        Inspector["PortInspector\n(Metadata & Actions)"]
        Store["Client State\n(Filters, Selection, Toasts, Theme)"]
        TopBar --> Store
        Table --> Store
        Inspector --> Store
    end

    subgraph IPC["Tauri v2 Bridge"]
        Commands["IPC Commands\n(get_port_snapshot, refresh_ports, stop/kill,\nopen_in_browser, reveal_in_folder, get_system_theme)"]
        Events["IPC Event Stream\n(ports:snapshot every 2s)"]
    end

    subgraph Core["Rust Backend (src-tauri)"]
        Monitor["2-Second Polling Loop\n(tokio interval)"]
        Scanner["OS Socket & Process Collector\n(Linux / macOS / Windows)"]
        Classifier["OS vs. 3rd-Party Classifier"]
        Enrichers["Metadata Enrichers\n(Frameworks, Runtimes, Docker via bollard)"]
        Actions["Action Handlers\n(SIGTERM/SIGKILL, Opener, System Theme)"]
    end

    UI <--> IPC
    IPC <--> Core
    Monitor --> Scanner
    Scanner --> Classifier
    Classifier --> Enrichers
    Enrichers --> Events
```

---

## Tech Stack

### Backend (Rust / Tauri v2)
- **[Tauri v2](https://v2.tauri.app/)** — Native desktop shell and IPC bridge (`tauri`, `tauri-plugin-opener`)
- **Async Runtime:** `tokio` (2-second polling loop and async Docker queries)
- **Process & Socket Inspection:**
  - `sysinfo` for cross-platform process metadata (PID, PPID, command line, CWD, CPU, memory, uptime)
  - Direct `/proc` parsing on Linux; `netstat2` on macOS and Windows
  - `libc` on Unix targets for `SIGTERM`/`SIGKILL` signal delivery
- **Docker Integration:** `bollard` (async Docker Engine API client over local Unix socket or Windows named pipe)

### Frontend (React / TypeScript)
- **React 19** + **TypeScript 5.7** + **Vite 6**
- **Tailwind CSS v4** with custom CSS design tokens for system-adaptive Dark/Light themes
- **TanStack Table v8** for high-density sorting, filtering, and row selection
- **Lucide Icons** for crisp toolbar and action iconography
- **Vitest** for frontend unit tests

---

## Cross-Platform OS Strategy

| Capability | Linux | macOS | Windows |
| :--- | :--- | :--- | :--- |
| **Port & PID Scanning** | `/proc/net/tcp*`, `/proc/net/udp*`, `/proc/<pid>/fd` + `sysinfo` | `netstat2` + `sysinfo` | `netstat2` (Win32 IP Helper API) + `sysinfo` |
| **OS vs. 3rd-Party Classification** | Binary path & core systemd unit heuristics (`/usr/lib/systemd`, `/sbin` vs user/3rd-party paths) | Bundle & system path heuristics (`/System/*`, `/usr/libexec/*` vs `/Applications/*`, Homebrew, user bins) | System path heuristics (`C:\Windows\System32` vs Program Files, AppData, user bins) |
| **Docker Engine** | `/var/run/docker.sock` / rootless socket via `bollard` | `/var/run/docker.sock` (Docker Desktop, OrbStack, Colima, Rancher) via `bollard` | `//./pipe/docker_engine` via `bollard` |
| **Process Control** | `kill(pid, SIGTERM / SIGKILL)` via `libc` | `kill(pid, SIGTERM / SIGKILL)` via `libc` | Native process termination |
| **Theme Detection** | `gsettings` (GNOME color scheme & Yaru accent color) | OS `prefers-color-scheme` | OS `prefers-color-scheme` |

---

## Repository Structure

```text
iPort/
├── .github/workflows/          # Cross-platform CI and automated Release pipelines
├── docs/                       # Documentation and screenshots
├── scripts/                    # Version bump and release readiness check scripts
├── src/                        # React + TypeScript frontend
│   ├── assets/                 # App branding icon
│   ├── components/
│   │   ├── table/              # PortTable, column definitions, PortInspector
│   │   ├── StatusBar.tsx       # Active port summary, OS toggle, shortcut hints
│   │   ├── ToastStack.tsx      # Action feedback notifications
│   │   └── TopBar.tsx          # Search bar, category chips, theme switcher
│   ├── hooks/                  # Port stream subscription & keyboard navigation
│   ├── lib/                    # Tauri IPC wrappers + browser preview fallback
│   ├── store/                  # Client UI state, theme persistence, kill arming
│   ├── styles/                 # Design tokens & Tailwind CSS setup
│   ├── types/                  # Shared TypeScript domain models
│   └── utils/                  # Filtering, formatting, and Vitest unit tests
└── src-tauri/                  # Rust backend & packaging config
    ├── capabilities/           # Tauri v2 capability permissions
    ├── icons/                  # Desktop icons (.png, .icns, .ico)
    ├── linux/                  # .desktop entry template for .deb/.rpm packages
    └── src/
        ├── actions/            # Process stop/kill, browser open, folder reveal, theme
        ├── classifier/         # Core OS vs. 3rd-party & category classification
        ├── enrichers/          # Framework/runtime detection & Docker correlation
        ├── monitor/            # 2-second polling scheduler & shared AppState
        ├── scanner/            # OS-specific TCP/UDP socket collectors
        ├── commands.rs         # Tauri IPC command handlers
        └── models.rs           # Shared Rust domain models
```
