import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  ActionResult,
  PortEntry,
  PortSnapshot,
  SnapshotCounts,
  SystemThemeInfo,
} from "../types/port";

export function isTauriRuntime(): boolean {
  return typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;
}

function computePreviewCounts(entries: PortEntry[]): SnapshotCounts {
  const counts: SnapshotCounts = {
    totalVisible: 0,
    dev: 0,
    docker: 0,
    services: 0,
    tunnels: 0,
    thirdParty: 0,
    system: 0,
  };
  for (const entry of entries) {
    if (entry.isCoreOs || entry.category === "system") {
      counts.system += 1;
      continue;
    }
    counts.totalVisible += 1;
    switch (entry.category) {
      case "dev":
        counts.dev += 1;
        break;
      case "docker":
        counts.docker += 1;
        break;
      case "service":
        counts.services += 1;
        break;
      case "tunnel":
        counts.tunnels += 1;
        break;
      case "third_party":
        counts.thirdParty += 1;
        break;
    }
  }
  return counts;
}

const PREVIEW_ENTRIES: PortEntry[] = [
    {
      id: "tcp:3000:127.0.0.1:4120",
      favoriteKey: "tcp:3000:project:web-admin",
      port: 3000,
      protocol: "tcp",
      bindAddress: "127.0.0.1",
      bindAddresses: ["127.0.0.1", "::1"],
      state: "LISTEN",
      pid: 4120,
      pids: [4120],
      ppid: 3980,
      processName: "node",
      exePath: "/usr/bin/node",
      commandLine: "node /home/dev/projects/web-admin/node_modules/.bin/next dev -p 3000",
      cwd: "/home/dev/projects/web-admin",
      projectName: "web-admin",
      cpuPercent: 1.4,
      memoryBytes: 156 * 1024 * 1024,
      uptimeSecs: 2540,
      sourceType: "local",
      category: "dev",
      isCoreOs: false,
      framework: "Next.js",
      runtime: "Node.js",
      serviceManager: "none",
      docker: null,
      availableActions: ["open_browser", "copy_url", "copy_port", "reveal_folder", "stop", "force_kill"],
    },
    {
      id: "tcp:5432:127.0.0.1:2890",
      favoriteKey: "tcp:5432:docker:postgres-dev",
      port: 5432,
      protocol: "tcp",
      bindAddress: "0.0.0.0",
      bindAddresses: ["0.0.0.0", "::"],
      state: "LISTEN",
      pid: 2890,
      pids: [2890, 2897],
      ppid: 1,
      processName: "docker-proxy",
      exePath: "/usr/bin/docker-proxy",
      commandLine: "/usr/bin/docker-proxy -proto tcp -host-ip 0.0.0.0 -host-port 5432 -container-port 5432",
      cwd: null,
      projectName: "iport-stack",
      cpuPercent: 0.2,
      memoryBytes: 22 * 1024 * 1024,
      uptimeSecs: 14800,
      sourceType: "docker",
      category: "docker",
      isCoreOs: false,
      framework: null,
      runtime: null,
      serviceManager: "docker",
      docker: {
        containerId: "e2d4f6a8c012",
        containerName: "postgres-dev",
        image: "postgres:16-alpine",
        status: "Up 4 hours",
        containerPort: 5432,
        composeProject: "iport-stack",
        composeService: "db",
      },
      availableActions: ["open_browser", "copy_url", "copy_port", "stop", "force_kill"],
    },
    {
      id: "tcp:5433:127.0.0.1:7124",
      favoriteKey: "tcp:5433:proc:ssh",
      port: 5433,
      protocol: "tcp",
      bindAddress: "127.0.0.1",
      bindAddresses: ["127.0.0.1"],
      state: "LISTEN",
      pid: 7124,
      pids: [7124],
      ppid: 6900,
      processName: "ssh",
      exePath: "/usr/bin/ssh",
      commandLine: "ssh -N -L 5433:127.0.0.1:5432 staging-db",
      cwd: "/home/dev",
      projectName: null,
      cpuPercent: 0.0,
      memoryBytes: 11 * 1024 * 1024,
      uptimeSecs: 820,
      sourceType: "tunnel",
      category: "tunnel",
      isCoreOs: false,
      framework: null,
      runtime: null,
      serviceManager: "none",
      docker: null,
      availableActions: ["open_browser", "copy_url", "copy_port", "reveal_folder", "stop", "force_kill"],
    },
    {
      id: "tcp:8000:0.0.0.0:4892",
      favoriteKey: "tcp:8000:project:api-core",
      port: 8000,
      protocol: "tcp",
      bindAddress: "0.0.0.0",
      bindAddresses: ["0.0.0.0"],
      state: "LISTEN",
      pid: 4892,
      pids: [4892],
      ppid: 4810,
      processName: "python3",
      exePath: "/usr/bin/python3",
      commandLine: "python3 -m uvicorn app.main:app --reload --port 8000",
      cwd: "/home/dev/projects/api-core",
      projectName: "api-core",
      cpuPercent: 0.6,
      memoryBytes: 84 * 1024 * 1024,
      uptimeSecs: 3920,
      sourceType: "local",
      category: "dev",
      isCoreOs: false,
      framework: "Uvicorn",
      runtime: "Python",
      serviceManager: "none",
      docker: null,
      availableActions: ["open_browser", "copy_url", "copy_port", "reveal_folder", "stop", "force_kill"],
    },
    {
      id: "tcp:11434:127.0.0.1:2104",
      favoriteKey: "tcp:11434:proc:ollama",
      port: 11434,
      protocol: "tcp",
      bindAddress: "127.0.0.1",
      bindAddresses: ["127.0.0.1"],
      state: "LISTEN",
      pid: 2104,
      pids: [2104],
      ppid: 1,
      processName: "ollama",
      exePath: "/usr/local/bin/ollama",
      commandLine: "/usr/local/bin/ollama serve",
      cwd: "/usr/share/ollama",
      projectName: null,
      cpuPercent: 0.3,
      memoryBytes: 642 * 1024 * 1024,
      uptimeSecs: 41200,
      sourceType: "third_party",
      category: "third_party",
      isCoreOs: false,
      framework: null,
      runtime: null,
      serviceManager: "none",
      docker: null,
      availableActions: ["open_browser", "copy_url", "copy_port", "reveal_folder", "stop", "force_kill"],
    },
    {
      id: "udp:53:127.0.0.53:612",
      favoriteKey: "udp:53:proc:systemd-resolved",
      port: 53,
      protocol: "udp",
      bindAddress: "127.0.0.53",
      bindAddresses: ["127.0.0.53"],
      state: "UNCONN",
      pid: 612,
      pids: [612],
      ppid: 1,
      processName: "systemd-resolved",
      exePath: "/usr/lib/systemd/systemd-resolved",
      commandLine: "/usr/lib/systemd/systemd-resolved",
      cwd: "/",
      projectName: null,
      cpuPercent: 0.0,
      memoryBytes: 18 * 1024 * 1024,
      uptimeSecs: 86400,
      sourceType: "system",
      category: "system",
      isCoreOs: true,
      framework: null,
      runtime: null,
      serviceManager: "systemd",
      docker: null,
      availableActions: ["copy_url", "copy_port", "stop", "force_kill"],
    },
];

const PREVIEW_SNAPSHOT: PortSnapshot = {
  timestampMs: Date.now(),
  counts: computePreviewCounts(PREVIEW_ENTRIES),
  entries: PREVIEW_ENTRIES,
};

export async function fetchPortSnapshot(): Promise<PortSnapshot> {
  if (!isTauriRuntime()) {
    return { ...PREVIEW_SNAPSHOT, timestampMs: Date.now() };
  }
  return invoke<PortSnapshot>("get_port_snapshot");
}

export async function refreshPortSnapshot(): Promise<PortSnapshot> {
  if (!isTauriRuntime()) {
    return { ...PREVIEW_SNAPSHOT, timestampMs: Date.now() };
  }
  return invoke<PortSnapshot>("refresh_ports");
}

export async function fetchSystemTheme(): Promise<SystemThemeInfo> {
  if (!isTauriRuntime()) {
    return {
      colorScheme: "default",
      gtkTheme: "Yaru",
      accentHex: "#e95420",
      accentDarkHex: "#f27447",
    };
  }
  return invoke<SystemThemeInfo>("get_system_theme");
}

export interface TrayFeedbackEvent {
  kind: "info" | "success" | "warning" | "error";
  message: string;
}

export async function subscribePortSnapshots(
  handler: (snapshot: PortSnapshot) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<PortSnapshot>("ports:snapshot", (event) => {
    handler(event.payload);
  });
}

export async function subscribeTrayFeedback(
  handler: (payload: TrayFeedbackEvent) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<TrayFeedbackEvent>("tray:feedback", (event) => {
    handler(event.payload);
  });
}

export async function subscribePopoverShown(
  handler: () => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen("tray:popover-shown", () => {
    handler();
  });
}

export async function hideTrayPopover(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke("hide_tray_popover");
}

export async function openMainWindow(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke("open_main_window");
}

export async function quitApp(): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke("quit_app");
}

export async function resizeTrayPopover(height: number): Promise<void> {
  if (!isTauriRuntime()) {
    return;
  }
  await invoke("resize_tray_popover", { height });
}

export async function copyTextNative(text: string): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    const ok = await copyToClipboard(text);
    return {
      ok,
      message: ok ? "Copied to clipboard" : "Failed to copy to clipboard",
      requiresElevation: false,
    };
  }
  return invoke<ActionResult>("copy_to_clipboard", { text });
}

const PREVIEW_FAVORITES_STORAGE_KEY = "iport:preview-favorites";

function loadPreviewFavorites(): string[] {
  try {
    const raw = localStorage.getItem(PREVIEW_FAVORITES_STORAGE_KEY);
    if (!raw) return [];
    const parsed = JSON.parse(raw);
    return Array.isArray(parsed)
      ? parsed.filter((item): item is string => typeof item === "string")
      : [];
  } catch {
    return [];
  }
}

export async function fetchFavorites(): Promise<string[]> {
  if (!isTauriRuntime()) {
    return loadPreviewFavorites();
  }
  return invoke<string[]>("get_favorites");
}

export async function toggleFavorite(favoriteKey: string): Promise<string[]> {
  if (!isTauriRuntime()) {
    const set = new Set(loadPreviewFavorites());
    if (set.has(favoriteKey)) {
      set.delete(favoriteKey);
    } else {
      set.add(favoriteKey);
    }
    const next = Array.from(set).sort();
    try {
      localStorage.setItem(PREVIEW_FAVORITES_STORAGE_KEY, JSON.stringify(next));
    } catch {
      // Ignore storage errors
    }
    return next;
  }
  return invoke<string[]>("toggle_favorite", { favoriteKey });
}

export async function subscribeFavoritesUpdated(
  handler: (favorites: string[]) => void,
): Promise<UnlistenFn> {
  if (!isTauriRuntime()) {
    return () => {};
  }
  return listen<string[]>("favorites:updated", (event) => {
    handler(event.payload);
  });
}

export async function stopProcess(pid: number): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    return { ok: false, message: "Process control requires Tauri desktop runtime.", requiresElevation: false };
  }
  return invoke<ActionResult>("stop_process", { pid });
}

export async function killProcess(pid: number): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    return { ok: false, message: "Process control requires Tauri desktop runtime.", requiresElevation: false };
  }
  return invoke<ActionResult>("kill_process", { pid });
}

export async function stopProcesses(pids: number[]): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    return { ok: false, message: "Process control requires Tauri desktop runtime.", requiresElevation: false };
  }
  return invoke<ActionResult>("stop_processes", { pids });
}

export async function killProcesses(pids: number[]): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    return { ok: false, message: "Process control requires Tauri desktop runtime.", requiresElevation: false };
  }
  return invoke<ActionResult>("kill_processes", { pids });
}

export async function openInBrowser(
  port: number,
  bindAddress: string,
  useHttps?: boolean,
): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    return { ok: false, message: "Browser launcher requires Tauri desktop runtime.", requiresElevation: false };
  }
  return invoke<ActionResult>("open_in_browser", { port, bindAddress, useHttps });
}

export async function revealInFolder(path: string): Promise<ActionResult> {
  if (!isTauriRuntime()) {
    return { ok: false, message: "File manager action requires Tauri desktop runtime.", requiresElevation: false };
  }
  return invoke<ActionResult>("reveal_in_folder", { path });
}

export async function copyToClipboard(text: string): Promise<boolean> {
  try {
    if (navigator.clipboard?.writeText) {
      await navigator.clipboard.writeText(text);
      return true;
    }
  } catch {
    // Fallback below
  }
  try {
    const el = document.createElement("textarea");
    el.value = text;
    el.style.position = "fixed";
    el.style.opacity = "0";
    document.body.appendChild(el);
    el.select();
    const ok = document.execCommand("copy");
    document.body.removeChild(el);
    return ok;
  } catch {
    return false;
  }
}
