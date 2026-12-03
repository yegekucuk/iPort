import type { FilterChip, PortEntry } from "../types/port";

export function filterEntries(
  entries: PortEntry[],
  activeChip: FilterChip,
  query: string,
  favorites?: Set<string>,
): PortEntry[] {
  const normalized = query.trim().toLowerCase();
  const portQuery = normalized.startsWith(":") ? normalized.slice(1) : normalized;

  return entries.filter((entry) => {
    if (activeChip === "all") {
      if (entry.isCoreOs) {
        return false;
      }
    } else if (activeChip === "favorites") {
      if (!favorites || !favorites.has(entry.favoriteKey)) {
        return false;
      }
    } else if (activeChip === "system") {
      if (!entry.isCoreOs && entry.category !== "system") {
        return false;
      }
    } else {
      if (entry.isCoreOs || entry.category !== activeChip) {
        return false;
      }
    }

    if (!normalized) {
      return true;
    }

    const haystack = [
      String(entry.port),
      `:${entry.port}`,
      entry.protocol,
      entry.processName,
      entry.framework ?? "",
      entry.runtime ?? "",
      entry.projectName ?? "",
      entry.bindAddress,
      ...(entry.bindAddresses ?? []),
      entry.pid !== null ? String(entry.pid) : "",
      ...(entry.pids ?? []).map(String),
      entry.commandLine,
      entry.cwd ?? "",
      entry.docker?.containerName ?? "",
      entry.docker?.image ?? "",
      entry.docker?.composeProject ?? "",
      entry.docker?.composeService ?? "",
    ]
      .join(" ")
      .toLowerCase();

    return haystack.includes(normalized) || (portQuery.length > 0 && String(entry.port).includes(portQuery));
  });
}

export function partitionByFavorites<T>(
  items: T[],
  isFavorite: (item: T) => boolean,
): T[] {
  const favorites: T[] = [];
  const rest: T[] = [];
  for (const item of items) {
    if (isFavorite(item)) {
      favorites.push(item);
    } else {
      rest.push(item);
    }
  }
  return [...favorites, ...rest];
}

export function categoryLabel(category: PortEntry["category"]): string {
  switch (category) {
    case "dev":
      return "Dev";
    case "docker":
      return "Docker";
    case "service":
      return "Service";
    case "tunnel":
      return "Tunnel";
    case "third_party":
      return "3rd-Party";
    case "system":
      return "System";
  }
}
