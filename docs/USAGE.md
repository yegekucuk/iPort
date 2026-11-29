# Usage Guide

iPort gives you real-time visibility and safe, keyboard-first control over every listening TCP and UDP port on your machine.

---

## Interface Overview

- **Top Bar:** Instant full-text search across ports, process names, frameworks, projects, command lines, and paths, plus manual refresh and theme switching (`System`, `Light`, `Dark`).
- **Category Filter Chips:** Filter the table with live counters for each category.
- **Port Table:** High-density, sortable table showing port, protocol, process/stack badges, category, bind address, PID, CPU/RAM usage, uptime, and quick inline actions.
- **Port Inspector:** Click any row (or navigate with the keyboard) to inspect the full command line, working directory, executable path, PID/PPID, bind state, Docker container metadata, and action buttons.
- **Status Bar:** Live active port count, one-click toggle to reveal hidden core OS ports, keyboard shortcut hints, and snapshot freshness indicator.

---

## Categories & OS Noise Filtering

By default, iPort **hides core OS daemons** (such as `systemd-resolved`, `mDNSResponder`, or `svchost`) so your main view stays focused on developer tools and user-installed software.

| Filter Chip | What It Shows |
| :--- | :--- |
| **All** | Every non-OS listening port (Dev, Docker, Services, Tunnels, and 3rd-Party) |
| **Dev** | Local development servers and runtimes (Next.js, Vite, React, Node, Bun, Deno, Python/FastAPI/Uvicorn/Django/Flask, Go, Rust, etc.) |
| **Docker** | Host ports mapped to local Docker containers (correlated with container name, image, status, and Compose project/service labels) |
| **Services** | Managed background services and local databases/infrastructure (PostgreSQL, Redis, MongoDB, systemd/launchd/Windows services, etc.) |
| **Tunnels** | Local port-forwards and tunnels (`ssh -L/-R/-D`, `kubectl port-forward`, `ngrok`, `cloudflared`) |
| **3rd-Party** | User-installed desktop apps and local runtimes listening on a port (e.g., Ollama, database GUIs, Spotify, Discord RPC) |
| **System** | Built-in OS daemons hidden from the default **All** view |

You can reveal OS ports anytime by clicking the **System** chip or the **"X OS ports hidden"** button in the status bar.

---

## Actions

Available actions adapt automatically to each entry (for example, UDP ports do not show **Open Browser**, and entries without a readable working directory hide **Files**):

- **Favorite (`f`):** Pins a process/port to the top of both the app table and the taskbar tray popover across restarts.
- **Open Browser:** Opens `http://localhost:<port>` (or the bound address, preferring IPv4 for dual-stack listeners) in your default browser.
- **Copy URL / Copy Port:** Copies the full URL or port number to your clipboard.
- **Files (Reveal Folder):** Opens the process working directory in your system file manager.
- **Stop (`SIGTERM`):** Sends a graceful termination signal to the owning process.
- **Force Kill (`SIGKILL`):** Two-step safety flow — click once to arm, then click again to force-terminate the process immediately.

---

## Keyboard Shortcuts

| Key | Action |
| :--- | :--- |
| `/` | Focus and select the search input |
| `Esc` | Clear search text, blur search input, or close the Port Inspector |
| `↓` or `j` | Select next row |
| `↑` or `k` | Select previous row |
| `r` | Trigger an immediate port scan refresh |
| `f` | Toggle Favorite for the selected row |
| `o` | Open the selected TCP port in your default browser |
| `c` | Copy the selected port's URL to clipboard |
| `x` | Gracefully stop (`SIGTERM`) the selected process |

---

## Themes

Click the theme button in the top-right corner to cycle between:

- **System** (default): Follows your OS light/dark preference and automatically adapts to GNOME / Ubuntu Yaru accent colors on Linux.
- **Light**
- **Dark**
