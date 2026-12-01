<p align="center">
  <img src="src-tauri/icons/128x128.png" width="84" height="84" alt="iPort icon" />
</p>

<h1 align="center">iPort</h1>

<p align="center">
  <strong>Manage listening ports in one place.</strong><br />
  A lightweight, cross-platform desktop app to inspect, classify, and control local dev servers, Docker containers, tunnels, and third-party apps.
</p>

<p align="center">
  <a href="https://iport.yegekucuk.me"><img src="https://img.shields.io/badge/website-iport.yegekucuk.me-e95420?style=flat-square" alt="Website" /></a>
  <a href="https://github.com/yegekucuk/iPort/releases"><img src="https://img.shields.io/github/v/release/yegekucuk/iPort?include_prereleases&style=flat-square" alt="Release" /></a>
  <a href="https://github.com/yegekucuk/iPort/actions/workflows/ci.yml"><img src="https://img.shields.io/github/actions/workflow/status/yegekucuk/iPort/ci.yml?branch=main&label=CI&style=flat-square" alt="CI" /></a>
  <img src="https://img.shields.io/badge/platform-Linux%20%7C%20macOS%20%7C%20Windows-lightgrey?style=flat-square" alt="Platforms" />
  <a href="LICENSE"><img src="https://img.shields.io/badge/license-MIT-blue?style=flat-square" alt="MIT License" /></a>
</p>

<p align="center">
  <img src="docs/assets/screenshot-dark.png" alt="iPort desktop interface in Dark theme" width="960" />
</p>

---

## Highlights

- **Live TCP & UDP scanning** across Linux, macOS, and Windows with 2-second snapshots (port, bind address, PID, command, CWD, CPU, RAM, uptime).
- **OS noise filtering** that hides core system daemons by default while surfacing dev servers, Docker containers, tunnels, services, and 3rd-party apps (with a 1-click **System** toggle).
- **Smart stack & Docker detection** recognizing frameworks/runtimes (Next.js, Vite, Node, Python/Uvicorn, Go, Rust, Postgres, Redis, and more) and correlating Docker container & Compose metadata.
- **Fast, keyboard-first actions** — search (`/`), navigate (`↑`/`↓`), open in browser (`o`), copy URL (`c`), reveal project folder, gracefully stop (`SIGTERM`), or two-step force kill (`SIGKILL`).
- **Lightweight native shell** built with Tauri v2, Rust, and React, with system-adaptive Dark/Light themes.

---

## Installation

Download the latest installer for your platform from [GitHub Releases](https://github.com/yegekucuk/iPort/releases):

| Platform | Package | Install / Run |
| :--- | :--- | :--- |
| **Debian / Ubuntu** | `.deb` | `sudo apt install ./iPort_<version>_amd64.deb` |
| **Fedora / RHEL** | `.rpm` | `sudo dnf install ./iPort-<version>-1.x86_64.rpm` |
| **Linux (Universal)** | `.AppImage` | `chmod +x iPort_<version>_amd64.AppImage && ./iPort_<version>_amd64.AppImage` |
| **macOS** | `.dmg` | Open `.dmg` (`aarch64` Apple Silicon or `x64` Intel) and drag **iPort** to Applications |
| **Windows** | `.msi` / `-setup.exe` | Run the MSI or NSIS (`-setup.exe`) installer |

Verify downloads using the `SHA256SUMS.txt` file attached to each release (`sha256sum -c SHA256SUMS.txt`).

> **Note:** Prebuilt binaries are not yet code-signed. See [Troubleshooting](docs/TROUBLESHOOTING.md) for macOS Gatekeeper and Windows SmartScreen steps.

---

## Documentation

- [Usage Guide](docs/USAGE.md) — Categories, actions, keyboard shortcuts, and themes
- [Architecture](docs/ARCHITECTURE.md) — System design, tech stack, OS strategy, and repo layout
- [Development & Releases](docs/DEVELOPMENT.md) — Prerequisites, local builds, tests, and release process
- [Troubleshooting](docs/TROUBLESHOOTING.md) — Unsigned app warnings, Linux/AppImage tips, Docker & permissions
- [Changelog](CHANGELOG.md) — Release history
- [Security Policy](SECURITY.md) — Vulnerability reporting

---

## License

Licensed under the [MIT License](LICENSE).
