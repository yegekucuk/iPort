# Troubleshooting

Common installation and runtime issues and how to resolve them.

---

## Unsigned Application Warnings

> Prebuilt binaries are not yet code-signed or notarized (planned for [Phase 6](ROADMAP.md)). Always verify downloads against the `SHA256SUMS.txt` attached to each GitHub Release.

### macOS — Gatekeeper ("cannot be opened" or "is damaged")

macOS quarantines unsigned apps downloaded from the internet. After dragging **iPort.app** into `/Applications`:

1. **Option A (Terminal):** Clear the quarantine attribute:
   ```bash
   xattr -cr /Applications/iPort.app
   ```
2. **Option B (System Settings):** Try opening **iPort**, then go to **System Settings → Privacy & Security**, scroll to the Security section, and click **Open Anyway**.

### Windows — SmartScreen ("Windows protected your PC")

When running the `.msi` or `-setup.exe` installer for the first time:

1. Click **More info**.
2. Click **Run anyway**.

---

## Linux Issues

### AppImage fails to launch (`dlopen(): error loading libfuse.so.2`)

Ubuntu 22.04+ and some newer distributions do not ship FUSE 2 by default. You have two options:

- **Install FUSE 2:**
  ```bash
  sudo apt install libfuse2
  ```
- **Or run without FUSE:**
  ```bash
  ./iPort_<version>_amd64.AppImage --appimage-extract-and-run
  ```

Alternatively, prefer the native `.deb` or `.rpm` package for your distribution.

### Docker containers are not enriched with container names / images

iPort connects to the local Docker Engine socket (`/var/run/docker.sock` or your rootless Docker socket) via `bollard`. If Docker ports show up as generic `docker-proxy` processes without container metadata:

1. Confirm Docker is running (`docker ps`).
2. Ensure your user has permission to access the Docker socket (e.g., belongs to the `docker` group on Linux):
   ```bash
   sudo usermod -aG docker "$USER"
   ```
   Log out and back in for the group change to take effect.

---

## Permissions & Process Metadata

### Some ports show limited metadata or cannot be stopped

Operating systems restrict non-privileged users from inspecting or terminating processes owned by `root`, `Administrator`, or other users:

- On **Linux**, reading `/proc/<pid>/cmdline`, `/proc/<pid>/cwd`, and `/proc/<pid>/fd` for another user's process is restricted by the kernel.
- Stopping or force-killing a root/Administrator-owned process will fail with a permission error. Native OS privilege escalation prompts (`pkexec` / macOS Authorization / Windows UAC) are planned for [Phase 5](ROADMAP.md).

---

## Development Issues

### `npm run tauri:dev` fails with `Port 8888 is already in use`

iPort's Vite dev server defaults to port `8888` (configured in `vite.config.ts` and `src-tauri/tauri.conf.json`). Stop the process currently occupying port `8888`, or temporarily update the port in both config files.
