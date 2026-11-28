# Development & Release Guide

This guide covers setting up a local development environment, running tests, building installers, and cutting a new release of iPort.

---

## Prerequisites

- **Node.js 22+** and **npm**
- **Rust stable toolchain** via [rustup](https://rustup.rs/) (including `clippy`)
- **Platform build tools:**
  - **Linux (Debian / Ubuntu):**
    ```bash
    sudo apt-get update && sudo apt-get install -y \
      libwebkit2gtk-4.1-dev libgtk-3-dev libayatana-appindicator3-dev \
      librsvg2-dev libxdo-dev libssl-dev patchelf rpm
    ```
  - **macOS:** Xcode Command Line Tools (`xcode-select --install`)
  - **Windows:** Visual Studio Build Tools (C++ workload) and WebView2 Runtime

---

## Local Development

```bash
# Install frontend dependencies
npm ci

# Run the full Tauri desktop app in development mode (Vite on port 8888)
npm run tauri:dev
```

> **Browser Preview Mode:** You can also run `npm run dev` and open `http://localhost:8888` in a regular browser to iterate on the UI with built-in mock port data (no Tauri runtime required).

---

## Testing & Verification

CI runs the following checks across `ubuntu-latest`, `macos-latest`, and `windows-latest`:

```bash
# Release metadata & version sync check
npm run release:check

# Frontend typecheck, unit tests, and production bundle
npm run typecheck
npm run test
npm run build

# Rust check, strict Clippy lints, and unit tests
cargo check --manifest-path src-tauri/Cargo.toml
cargo clippy --manifest-path src-tauri/Cargo.toml --all-targets -- -D warnings
cargo test --manifest-path src-tauri/Cargo.toml
```

---

## Local Packaging

```bash
# Build native installers for the current OS
npm run tauri:build

# Or build a specific Linux package target
npm run package:deb
npm run package:rpm
npm run package:appimage
```

Generated installers are written to `src-tauri/target/release/bundle/`.

---

## Cutting a Release

1. Bump the version consistently across `package.json`, `package-lock.json`, `src-tauri/tauri.conf.json`, and `src-tauri/Cargo.toml`:
   ```bash
   npm run release:version -- 0.2.0
   cargo check --manifest-path src-tauri/Cargo.toml
   ```
2. Update [CHANGELOG.md](../CHANGELOG.md) with the release notes and verify metadata:
   ```bash
   npm run release:check
   ```
3. Commit and push a matching annotated SemVer tag (`v0.2.0`):
   ```bash
   git add -A && git commit -m "chore: release v0.2.0"
   git tag -a v0.2.0 -m "Release v0.2.0"
   git push origin main --follow-tags
   ```
4. The [`.github/workflows/release.yml`](../.github/workflows/release.yml) workflow automatically builds installers for Linux (`.deb`, `.rpm`, `.AppImage`), macOS (`.dmg` Apple Silicon & Intel), and Windows (`.msi`, `-setup.exe`), generates `SHA256SUMS.txt`, and uploads everything to a **draft GitHub Release** ready to review and publish.
