# Changelog

All notable changes to **iPort** will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-03

### Added
- 3-pane desktop workbench (`Sidebar`, single-row `TopBar` with `?` keyboard shortcuts popover, and slide-in `PortInspector`).
- Dedicated **Favorites** sidebar view with `filterEntries` favorites filtering support.
- Offline bundled `Inter` and `JetBrains Mono` fonts (`@fontsource/inter`, `@fontsource/jetbrains-mono`).
- Signature iPort **Obsidian Dark** and **Crisp Porcelain Light** color palette.
- Quick-action Tray Popover redesign with hover-revealed Open/Copy buttons and a compact horizontal action strip (`Folder`, `Favorite`, `Stop`, `Force Kill`).

### Changed
- Replaced GNOME runtime accent color overrides and the bottom `StatusBar` with a sidebar live-status footer and 3-way theme switcher (`System` / `Light` / `Dark`).
- Removed table badge/pill clutter in favor of plain muted protocol text, inline stack context, 6px semantic category dots, hover-revealed quick actions, and responsive column hiding when `PortInspector` is open.
- Renamed built installer packages from `i-port` to `iport` across Linux (`.deb`, `.rpm`, `.AppImage`), macOS (`.dmg`), and Windows (`.msi`, `-setup.exe`), with `.deb` `replaces`/`conflicts` and `.rpm` `obsoletes` for clean upgrades from `i-port` while preserving the `iPort` display name in the window title, Linux desktop entry, and macOS bundle.

## [0.1.2] - 2026-11-29

### Added
- Custom taskbar tray popover (`tray-popover` window, anchored via `GtkStatusIcon` on Linux X11 with automatic native AppIndicator fallback on pure Wayland, and native tray left-click on macOS/Windows) that stays open on **Refresh**, **Add/Remove Favorites**, **Copy URL**, **Reveal Folder**, **Stop Process**, and **Force Kill**, and closes only on **Open iPort**, **Quit iPort**, **Open in Browser**, **Escape**, or clicking outside.
- Persistent process favorites (`favorites.json` in app config directory) with row/inspector star toggle, `f` keyboard shortcut, tray `Add to Favorites` / `Remove from Favorites` toggle, pinned top ordering in the app table, and priority top ordering in the system tray menu.
- IPv4 + IPv6 dual-stack deduplication across both the app table and system tray (merging same-PID dual-stack listeners, separate-PID Docker `docker-proxy` pairs, and unresolved/synthetic dual-stack sockets), compact `+v6` bind badge with full addresses in the inspector, and multi-PID Stop/Force Kill support.

### Fixed
- Fixed system tray **Refresh** causing the app to crash/close on Linux by mutating dynamic tray menu entries in place on a persistent `Menu`, routing all tray/window UI operations onto the GTK main thread, serializing refreshes, and adding an `ExitRequested` guard for tray-resident lifecycle.

## [0.1.1] - 2026-11-29

### Added
- Native system tray / menu bar shortcut with Ubuntu GNOME AppIndicator support, theme-adaptive `iP` monochrome icons, live listening port submenus (`Open in Browser`, `Copy URL`, `Reveal Folder`, `Stop Process`, `Force Kill`), hide-to-tray on window close, and single-instance window focus.

### Removed
- Removed `docs/ROADMAP.md` and roadmap references from documentation.

## [0.1.0] - 2026-11-25

### Added
- Cross-platform TCP & UDP listening port scanner for Linux, macOS, and Windows with 2-second live polling snapshots.
- OS vs. 3rd-party application classifier that hides core OS daemons by default while surfacing dev servers, Docker containers, tunnels, background services, and third-party apps.
- Smart framework & runtime detection (Next.js, Vite, React, Node/Bun/Deno, Python/FastAPI/Uvicorn/Django/Flask, Go, Rust, PostgreSQL, Redis, MongoDB, and more) plus Docker container correlation via `bollard`.
- High-density searchable, sortable desktop table with quick filter chips (`All`, `Dev`, `Docker`, `Services`, `Tunnels`, `3rd-Party`, `System`), keyboard navigation, and port detail inspector.
- Developer quick actions: open in browser, copy URL/port, reveal working directory, graceful stop (`SIGTERM`), and two-step force kill (`SIGKILL`).
- System-adaptive Light/Dark themes with GNOME/Yaru accent color synchronization.
- Cross-platform packaging and automated GitHub Releases for Linux (`.deb`, `.rpm`, `.AppImage`), macOS (`.dmg` Apple Silicon & Intel), and Windows (`.msi`, `-setup.exe`).

[Unreleased]: https://github.com/yegekucuk/iPort/compare/v0.2.0...HEAD
[0.2.0]: https://github.com/yegekucuk/iPort/compare/v0.1.2...v0.2.0
[0.1.2]: https://github.com/yegekucuk/iPort/compare/v0.1.1...v0.1.2
[0.1.1]: https://github.com/yegekucuk/iPort/compare/v0.1.0...v0.1.1
[0.1.0]: https://github.com/yegekucuk/iPort/releases/tag/v0.1.0
