import type { PortEntry, Protocol } from "../types/port";

export const MAX_TRAY_ENTRIES = 15;

const MAX_PRIMARY_CHARS = 24;
const MAX_SUFFIX_CHARS = 18;
const MAX_LABEL_CHARS = 48;

export interface TraySelectionResult {
  totalVisible: number;
  items: PortEntry[];
}

function protocolRank(protocol: Protocol): number {
  return protocol === "tcp" ? 0 : 1;
}

function compareOptionalPid(a: number | null, b: number | null): number {
  if (a === b) return 0;
  if (a === null) return -1;
  if (b === null) return 1;
  return a - b;
}

function compareStrings(a: string, b: string): number {
  if (a === b) return 0;
  return a < b ? -1 : 1;
}

export function selectTrayEntries(
  entries: PortEntry[],
  favorites: ReadonlySet<string>,
): TraySelectionResult {
  const visible = entries.filter(
    (entry) => !entry.isCoreOs || favorites.has(entry.favoriteKey),
  );

  const totalVisible = visible.length;

  visible.sort((a, b) => {
    const aFav = favorites.has(a.favoriteKey) ? 1 : 0;
    const bFav = favorites.has(b.favoriteKey) ? 1 : 0;
    if (bFav !== aFav) {
      return bFav - aFav;
    }
    if (a.port !== b.port) {
      return a.port - b.port;
    }
    const protoDiff = protocolRank(a.protocol) - protocolRank(b.protocol);
    if (protoDiff !== 0) {
      return protoDiff;
    }
    const pidDiff = compareOptionalPid(a.pid, b.pid);
    if (pidDiff !== 0) {
      return pidDiff;
    }
    return compareStrings(a.id, b.id);
  });

  return {
    totalVisible,
    items: visible.slice(0, MAX_TRAY_ENTRIES),
  };
}

export function formatTrayHeader(totalVisible: number): string {
  if (totalVisible === 0) {
    return "No active listening ports";
  }
  return `Listening Processes (${totalVisible})`;
}

export function truncateChars(input: string, maxChars: number): string {
  const chars = Array.from(input);
  if (chars.length <= maxChars) {
    return input;
  }
  if (maxChars <= 1) {
    return "…";
  }
  return `${chars.slice(0, maxChars - 1).join("")}…`;
}

function nonEmptyTrimmed(value: string | null | undefined): string | null {
  if (!value) return null;
  const trimmed = value.trim();
  return trimmed.length > 0 ? trimmed : null;
}

function eqIgnoreAsciiCase(a: string, b: string): boolean {
  return a.toLowerCase() === b.toLowerCase();
}

export function formatTrayRowLabel(entry: PortEntry): string {
  let rawPrimary: string;
  let rawSuffix: string | null;

  if (entry.docker) {
    const container = nonEmptyTrimmed(entry.docker.containerName);
    rawPrimary = container ?? entry.processName.trim();
    rawSuffix = "Docker";
  } else {
    const framework = nonEmptyTrimmed(entry.framework);
    if (framework) {
      const project = nonEmptyTrimmed(entry.projectName);
      rawPrimary = framework;
      rawSuffix =
        project && !eqIgnoreAsciiCase(project, framework) ? project : null;
    } else {
      rawPrimary = entry.processName.trim();
      if (entry.category === "docker") {
        rawSuffix = "Docker";
      } else {
        const project = nonEmptyTrimmed(entry.projectName);
        rawSuffix =
          project && !eqIgnoreAsciiCase(project, rawPrimary) ? project : null;
      }
    }
  }

  const primary =
    rawPrimary.length === 0
      ? "unknown"
      : truncateChars(rawPrimary, MAX_PRIMARY_CHARS);

  const full = rawSuffix
    ? `${entry.port} · ${primary} (${truncateChars(rawSuffix, MAX_SUFFIX_CHARS)})`
    : `${entry.port} · ${primary}`;

  return truncateChars(full, MAX_LABEL_CHARS);
}
