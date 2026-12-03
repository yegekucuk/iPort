import { describe, expect, it } from "vitest";
import type { PortEntry } from "../../types/port";
import { filterEntries, partitionByFavorites } from "../filter";
import {
  formatTrayHeader,
  formatTrayRowLabel,
  MAX_TRAY_ENTRIES,
  selectTrayEntries,
  truncateChars,
} from "../tray";
import {
  buildPortUrl,
  entryPids,
  formatBindAddresses,
  formatCpu,
  formatMemory,
  formatUptime,
  hasMergedIpv6,
  isIpv6Address,
  shortenPath,
} from "../format";

function makeEntry(overrides: Partial<PortEntry>): PortEntry {
  return {
    id: "tcp:3000:127.0.0.1:100",
    favoriteKey: "tcp:3000:project:web-admin",
    port: 3000,
    protocol: "tcp",
    bindAddress: "127.0.0.1",
    bindAddresses: ["127.0.0.1"],
    state: "LISTEN",
    pid: 100,
    pids: [100],
    ppid: 1,
    processName: "node",
    exePath: "/usr/bin/node",
    commandLine: "node next dev",
    cwd: "/home/dev/projects/web-admin",
    projectName: "web-admin",
    cpuPercent: 1.2,
    memoryBytes: 128 * 1024 * 1024,
    uptimeSecs: 185,
    sourceType: "local",
    category: "dev",
    isCoreOs: false,
    framework: "Next.js",
    runtime: "Node.js",
    serviceManager: "none",
    docker: null,
    availableActions: ["open_browser", "copy_url", "stop", "force_kill"],
    ...overrides,
  };
}

describe("format utilities", () => {
  it("formats memory bytes cleanly", () => {
    expect(formatMemory(0)).toBe("—");
    expect(formatMemory(1536)).toBe("2 KB");
    expect(formatMemory(5 * 1024 * 1024)).toBe("5.0 MB");
    expect(formatMemory(2.5 * 1024 * 1024 * 1024)).toBe("2.5 GB");
  });

  it("formats cpu and uptime", () => {
    expect(formatCpu(0.01)).toBe("0.0%");
    expect(formatCpu(12.34)).toBe("12.3%");
    expect(formatUptime(null)).toBe("—");
    expect(formatUptime(42)).toBe("42s");
    expect(formatUptime(125)).toBe("2m");
    expect(formatUptime(3780)).toBe("1h 3m");
    expect(formatUptime(90000)).toBe("1d 1h");
  });

  it("builds browser URLs and shortens home paths", () => {
    expect(buildPortUrl(3000, "0.0.0.0")).toBe("http://localhost:3000");
    expect(buildPortUrl(8000, "::")).toBe("http://localhost:8000");
    expect(buildPortUrl(8443, "::1")).toBe("https://[::1]:8443");
    expect(shortenPath("/home/yegekucuk/Documents/development/tools/iport", 40)).toBe(
      "~/Documents/development/tools/iport",
    );
    expect(
      shortenPath("/home/yegekucuk/Documents/development/tools/iport/apps/web", 32),
    ).toBe("~/Documents…ols/iport/apps/web");
  });

  it("identifies IPv6 addresses", () => {
    expect(isIpv6Address("::1")).toBe(true);
    expect(isIpv6Address("::")).toBe(true);
    expect(isIpv6Address(" [::1] ")).toBe(true);
    expect(isIpv6Address("fe80::1")).toBe(true);
    expect(isIpv6Address("127.0.0.1")).toBe(false);
    expect(isIpv6Address("0.0.0.0")).toBe(false);
    expect(isIpv6Address("*")).toBe(false);
    expect(isIpv6Address("")).toBe(false);
  });

  it("resolves merged and fallback PIDs via entryPids", () => {
    expect(entryPids({ pid: 100, pids: [100, 105] })).toEqual([100, 105]);
    expect(entryPids({ pid: 100, pids: [] })).toEqual([100]);
    expect(entryPids({ pid: 100 })).toEqual([100]);
    expect(entryPids({ pid: null, pids: [204] })).toEqual([204]);
    expect(entryPids({ pid: null, pids: [] })).toEqual([]);
    expect(entryPids({ pid: null })).toEqual([]);
  });
});

describe("filterEntries", () => {
  const devEntry = makeEntry({ id: "dev-3000", port: 3000, category: "dev", isCoreOs: false });
  const thirdPartyEntry = makeEntry({
    id: "3p-11434",
    port: 11434,
    processName: "ollama",
    framework: null,
    runtime: null,
    projectName: null,
    sourceType: "third_party",
    category: "third_party",
    isCoreOs: false,
  });
  const osEntry = makeEntry({
    id: "os-53",
    port: 53,
    protocol: "udp",
    processName: "systemd-resolved",
    framework: null,
    runtime: null,
    projectName: null,
    sourceType: "system",
    category: "system",
    isCoreOs: true,
  });

  const dockerEntry = makeEntry({
    id: "docker-8888",
    port: 8888,
    processName: "docker-proxy",
    framework: null,
    runtime: null,
    projectName: "hermes",
    sourceType: "docker",
    category: "docker",
    serviceManager: "docker",
    docker: {
      containerId: "abcdef123456",
      containerName: "hermes-searxng",
      image: "searxng/searxng",
      status: "Up 3 hours",
      containerPort: 8080,
      composeProject: "hermes",
      composeService: "searxng",
    },
  });

  const all = [devEntry, dockerEntry, thirdPartyEntry, osEntry];

  it("hides core OS ports on 'all' while preserving 3rd-party and docker apps", () => {
    const visible = filterEntries(all, "all", "");
    expect(visible.map((e) => e.id)).toEqual(["dev-3000", "docker-8888", "3p-11434"]);
  });

  it("reveals core OS ports only on 'system' chip", () => {
    const systemOnly = filterEntries(all, "system", "");
    expect(systemOnly.map((e) => e.id)).toEqual(["os-53"]);
  });

  it("filters by category chip and search query including Docker metadata", () => {
    expect(filterEntries(all, "third_party", "").map((e) => e.id)).toEqual(["3p-11434"]);
    expect(filterEntries(all, "docker", "").map((e) => e.id)).toEqual(["docker-8888"]);
    expect(filterEntries(all, "all", ":3000").map((e) => e.id)).toEqual(["dev-3000"]);
    expect(filterEntries(all, "all", "ollama").map((e) => e.id)).toEqual(["3p-11434"]);
    expect(filterEntries(all, "all", "next.js").map((e) => e.id)).toEqual(["dev-3000"]);
    expect(filterEntries(all, "all", "searxng").map((e) => e.id)).toEqual(["docker-8888"]);
  });

  it("matches merged IPv6 addresses and detects +v6 badge", () => {
    const dualStack = makeEntry({
      id: "dual-3000",
      bindAddress: "127.0.0.1",
      bindAddresses: ["127.0.0.1", "::1"],
      pids: [100, 105],
    });
    expect(hasMergedIpv6(dualStack.bindAddresses, dualStack.bindAddress)).toBe(true);
    expect(hasMergedIpv6(["127.0.0.1"], "127.0.0.1")).toBe(false);
    expect(hasMergedIpv6(["::1"], "::1")).toBe(false);
    expect(formatBindAddresses(dualStack.bindAddresses, dualStack.bindAddress)).toBe(
      "127.0.0.1, ::1",
    );
    expect(filterEntries([dualStack], "all", "::1").map((e) => e.id)).toEqual(["dual-3000"]);
    expect(filterEntries([dualStack], "all", "105").map((e) => e.id)).toEqual(["dual-3000"]);
  });

  it("pins favorites to the top while preserving relative sort order", () => {
    const ordered = [
      makeEntry({ id: "a", favoriteKey: "tcp:3000:proc:a", port: 3000 }),
      makeEntry({ id: "b", favoriteKey: "tcp:5000:proc:b", port: 5000 }),
      makeEntry({ id: "c", favoriteKey: "tcp:8000:proc:c", port: 8000 }),
      makeEntry({ id: "d", favoriteKey: "tcp:9000:proc:d", port: 9000 }),
    ];
    const favs = new Set(["tcp:8000:proc:c", "tcp:5000:proc:b"]);
    const pinned = partitionByFavorites(ordered, (e) => favs.has(e.favoriteKey));
    expect(pinned.map((e) => e.id)).toEqual(["b", "c", "a", "d"]);
  });

  it("filters to favorited entries (including core OS) on 'favorites' chip and respects search query", () => {
    const devFav = makeEntry({
      id: "dev-3000",
      favoriteKey: "tcp:3000:project:web-admin",
      port: 3000,
      category: "dev",
      isCoreOs: false,
    });
    const thirdPartyFav = makeEntry({
      id: "3p-11434",
      favoriteKey: "tcp:11434:proc:ollama",
      port: 11434,
      processName: "ollama",
      framework: null,
      runtime: null,
      projectName: null,
      sourceType: "third_party",
      category: "third_party",
      isCoreOs: false,
    });
    const osFav = makeEntry({
      id: "os-53",
      favoriteKey: "udp:53:proc:systemd-resolved",
      port: 53,
      protocol: "udp",
      processName: "systemd-resolved",
      framework: null,
      runtime: null,
      projectName: null,
      sourceType: "system",
      category: "system",
      isCoreOs: true,
    });
    const list = [devFav, thirdPartyFav, osFav];
    const favorites = new Set([devFav.favoriteKey, osFav.favoriteKey]);

    expect(filterEntries(list, "favorites", "", favorites).map((e) => e.id)).toEqual([
      "dev-3000",
      "os-53",
    ]);
    expect(filterEntries(list, "favorites", "resolved", favorites).map((e) => e.id)).toEqual([
      "os-53",
    ]);
    expect(filterEntries(list, "favorites", "").map((e) => e.id)).toEqual([]);
    expect(filterEntries(list, "favorites", "", new Set()).map((e) => e.id)).toEqual([]);
  });
});

describe("tray utilities", () => {
  it("filters out core OS entries unless favorited and prioritizes favorites first", () => {
    const entries = [
      makeEntry({
        id: "tcp:8000:127.0.0.1:200",
        favoriteKey: "tcp:8000:proc:python3",
        port: 8000,
        pid: 200,
        isCoreOs: false,
      }),
      makeEntry({
        id: "tcp:80:0.0.0.0:100",
        favoriteKey: "tcp:80:proc:apache2",
        port: 80,
        pid: 100,
        isCoreOs: false,
      }),
      makeEntry({
        id: "udp:53:127.0.0.53:50",
        favoriteKey: "udp:53:proc:systemd-resolved",
        port: 53,
        protocol: "udp",
        pid: 50,
        isCoreOs: true,
      }),
      makeEntry({
        id: "tcp:631:127.0.0.1:60",
        favoriteKey: "tcp:631:proc:cupsd",
        port: 631,
        pid: 60,
        isCoreOs: true,
      }),
    ];

    const withoutFavs = selectTrayEntries(entries, new Set());
    expect(withoutFavs.totalVisible).toBe(2);
    expect(withoutFavs.items.map((e) => e.id)).toEqual([
      "tcp:80:0.0.0.0:100",
      "tcp:8000:127.0.0.1:200",
    ]);

    const withFavs = selectTrayEntries(
      entries,
      new Set(["tcp:8000:proc:python3", "udp:53:proc:systemd-resolved"]),
    );
    expect(withFavs.totalVisible).toBe(3);
    expect(withFavs.items.map((e) => e.id)).toEqual([
      "udp:53:127.0.0.53:50",
      "tcp:8000:127.0.0.1:200",
      "tcp:80:0.0.0.0:100",
    ]);
  });

  it("sorts deterministically by port, tcp before udp, pid asc (null first), then id", () => {
    const entries = [
      makeEntry({ id: "b", favoriteKey: "k1", port: 3000, protocol: "udp", pid: 10 }),
      makeEntry({ id: "z", favoriteKey: "k2", port: 3000, protocol: "tcp", pid: 20 }),
      makeEntry({ id: "a", favoriteKey: "k3", port: 3000, protocol: "tcp", pid: 20 }),
      makeEntry({ id: "n", favoriteKey: "k4", port: 3000, protocol: "tcp", pid: null }),
      makeEntry({ id: "low", favoriteKey: "k5", port: 3000, protocol: "tcp", pid: 5 }),
    ];

    const result = selectTrayEntries(entries, new Set());
    expect(result.items.map((e) => e.id)).toEqual(["n", "low", "a", "z", "b"]);
  });

  it("caps selected entries at 15 while reporting full totalVisible count and preserving favorites", () => {
    const entries: PortEntry[] = [];
    for (let i = 0; i < 20; i += 1) {
      const port = 3000 + i;
      entries.push(
        makeEntry({
          id: `tcp:${port}:127.0.0.1:${100 + i}`,
          favoriteKey: `tcp:${port}:proc:app-${i}`,
          port,
          pid: 100 + i,
          isCoreOs: false,
        }),
      );
    }

    const favorites = new Set(["tcp:3019:proc:app-19", "tcp:3018:proc:app-18"]);
    const result = selectTrayEntries(entries, favorites);

    expect(result.totalVisible).toBe(20);
    expect(result.items).toHaveLength(MAX_TRAY_ENTRIES);
    expect(result.items[0].port).toBe(3018);
    expect(result.items[1].port).toBe(3019);
    expect(result.items[2].port).toBe(3000);
    expect(result.items[14].port).toBe(3012);
  });

  it("formats tray headers and clean row labels without star prefixes", () => {
    expect(formatTrayHeader(0)).toBe("No active listening ports");
    expect(formatTrayHeader(7)).toBe("Listening Processes (7)");

    const dockerEntry = makeEntry({
      port: 3443,
      processName: "docker-proxy",
      framework: null,
      projectName: "hukukdanismanim",
      category: "docker",
      docker: {
        containerId: "1234567890ab",
        containerName: "hukukdanismanim-frontend",
        image: "node:20",
        status: "Up 2 hours",
        containerPort: 3000,
        composeProject: "hukukdanismanim",
        composeService: "frontend",
      },
    });
    expect(formatTrayRowLabel(dockerEntry)).toBe(
      "3443 · hukukdanismanim-frontend (Docker)",
    );

    const plainProcess = makeEntry({
      port: 80,
      processName: "apache2",
      framework: null,
      projectName: null,
      docker: null,
      category: "service",
    });
    expect(formatTrayRowLabel(plainProcess)).toBe("80 · apache2");

    const frameworkWithProject = makeEntry({
      port: 3000,
      processName: "node",
      framework: "Next.js",
      projectName: "web-admin",
      docker: null,
    });
    expect(formatTrayRowLabel(frameworkWithProject)).toBe(
      "3000 · Next.js (web-admin)",
    );

    const duplicateProjectName = makeEntry({
      port: 5173,
      processName: "vite",
      framework: "Vite",
      projectName: "vite",
      docker: null,
    });
    expect(formatTrayRowLabel(duplicateProjectName)).toBe("5173 · Vite");

    const dockerCategoryWithoutMeta = makeEntry({
      port: 5432,
      processName: "docker-proxy",
      framework: null,
      projectName: null,
      category: "docker",
      docker: null,
    });
    expect(formatTrayRowLabel(dockerCategoryWithoutMeta)).toBe(
      "5432 · docker-proxy (Docker)",
    );

    const unknownProcess = makeEntry({
      port: 9000,
      processName: "   ",
      framework: null,
      projectName: null,
      docker: null,
    });
    expect(formatTrayRowLabel(unknownProcess)).toBe("9000 · unknown");

    const longDocker = makeEntry({
      port: 12345,
      processName: "docker-proxy",
      framework: null,
      projectName: "very-long-project-name-for-truncation",
      docker: {
        containerId: "abcdef123456",
        containerName: "extremely-long-docker-container-name-exceeding-limit",
        image: "nginx",
        status: "Up",
        containerPort: 80,
        composeProject: null,
        composeService: null,
      },
    });
    const longLabel = formatTrayRowLabel(longDocker);
    expect(Array.from(longLabel).length).toBeLessThanOrEqual(48);
    expect(longLabel).toBe("12345 · extremely-long-docker-c… (Docker)");
    expect(longLabel.startsWith("★")).toBe(false);
    expect(truncateChars("abcdef", 4)).toBe("abc…");
  });
});
