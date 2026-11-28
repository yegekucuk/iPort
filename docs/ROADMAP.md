# Roadmap

iPort is currently at **v0.1.0** — **Phase 0 (Foundation)** and **Phase 1 (MVP)** are implemented and verified.

---

## Completed

### Phase 0 — Foundation & Project Setup
- [x] Tauri v2 + React 19 + TypeScript + Vite + Tailwind CSS v4 workspace
- [x] Shared domain models (`PortEntry`, `SourceType`, `AppCategory`, `ServiceManager`, `ManagedAction`) across Rust and TypeScript
- [x] System-adaptive Dark & Light design tokens (including GNOME/Yaru accent sync)
- [x] Cross-platform GitHub Actions CI (`ubuntu-latest`, `macos-latest`, `windows-latest`) and automated Release workflows (`.deb`, `.rpm`, `.AppImage`, `.dmg`, `.msi`, `-setup.exe`, `SHA256SUMS.txt`)

### Phase 1 — MVP: Core Port Scanner, Classification & High-Density Table
- [x] Cross-platform TCP & UDP listening port collector (port, protocol, bind address, PID, PPID, command line, CWD, CPU, RAM, uptime)
- [x] Fixed 2-second live polling loop emitting normalized snapshots to the UI
- [x] OS vs. 3rd-Party classifier (hides core OS daemons by default; surfaces all third-party installed apps)
- [x] Smart framework, runtime, and Docker container correlation (`bollard`)
- [x] High-density searchable, sortable desktop table with quick filter chips (`All`, `Dev`, `Docker`, `Services`, `Tunnels`, `3rd-Party`, `System`) and Port Inspector
- [x] Quick developer actions: Open in Browser, Copy URL/Port, Reveal Project Folder, Graceful Stop (`SIGTERM`), and two-step Force Kill (`SIGKILL`)

---

## Planned

### Phase 2 — Hybrid UX: System Tray Popover, Live Badge & Global Hotkey
- [ ] System Tray / Menu Bar integration with live active non-OS port count badge
- [ ] Compact Tray Popover for rapid lookup, 1-click browser open, and quick stop/kill
- [ ] Seamless toggle between Tray Popover and Full Dashboard window (keep running in background when closed)
- [ ] Global Keyboard Shortcut (Command Palette mode, e.g. `Cmd/Ctrl + Shift + P`)
- [ ] Launch at Login support via `tauri-plugin-autostart`

### Phase 3 — Deep Docker & Compose Controls
- [ ] Docker lifecycle controls: `docker stop` / `docker restart` for individual containers or entire Compose stacks
- [ ] Integrated Log Viewer drawer in the Dashboard for streaming & searching container logs

### Phase 4 — Background Service Managers & Tunnels
- [ ] **PM2 Integration:** Detect PM2-managed apps/clusters with `pm2 stop` / `pm2 restart` and log tailing
- [ ] **OS Service Managers:** Clean manager-aware stop/restart for Homebrew Services (macOS), `systemd` (Linux), `launchd` (macOS), and Windows Services to prevent auto-respawn
- [ ] **Rich Tunnel Parsing:** Surface SSH tunnel targets (`-L`, `-R`, `-D`), `kubectl port-forward` namespace/pod/service metadata, and public URLs for `ngrok` / `cloudflared`

### Phase 5 — Persistence, Offline Restart, Safe List & Elevated Controls
- [ ] Embedded SQLite storage for local user state and preferences
- [ ] Custom aliases and pinned favorites
- [ ] Offline History & one-click local dev server restart (command + CWD capture with managed stdout/stderr logs)
- [ ] Protected Ports (Safe List) to guard critical services (`5432`, `22`, `6379`, etc.) against accidental termination
- [ ] Native OS notifications on pinned service crashes or port conflicts
- [ ] Root / Administrator elevated actions via native OS prompts (`pkexec`, macOS Authorization, Windows UAC)

### Phase 6 — Polish, Settings & Distribution
- [ ] Settings panel (polling interval, global hotkey, OS-noise allow/deny overrides, default safe list, theme)
- [ ] Performance tuning under heavy port loads (100+ listening sockets & multi-container stacks)
- [ ] Code signing, macOS notarization, and in-app auto-updater
