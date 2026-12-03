import { createColumnHelper, type ColumnDef } from "@tanstack/react-table";
import { Copy, ExternalLink, Square, Star, Zap } from "lucide-react";
import type { PortEntry } from "../../types/port";
import { categoryLabel } from "../../utils/filter";
import {
  entryPids,
  formatBindAddresses,
  formatCpu,
  formatMemory,
  formatUptime,
  hasMergedIpv6,
  shortenPath,
} from "../../utils/format";

export interface TableActionCallbacks {
  selectedId: string | null;
  pendingKillId: string | null;
  busyPids: Set<number>;
  favorites: Set<string>;
  onToggleFavorite: (entry: PortEntry) => void;
  onOpenBrowser: (entry: PortEntry) => void;
  onCopyUrl: (entry: PortEntry) => void;
  onStopProcess: (entry: PortEntry) => void;
  onForceKillClick: (entry: PortEntry) => void;
}

const columnHelper = createColumnHelper<PortEntry>();

export function categoryDotColor(category: PortEntry["category"]): string {
  switch (category) {
    case "dev":
      return "var(--accent)";
    case "docker":
      return "#0ea5e9";
    case "service":
      return "#f59e0b";
    case "tunnel":
      return "#8b5cf6";
    case "third_party":
      return "#10b981";
    case "system":
      return "var(--fg-muted)";
  }
}

export function buildPortColumns(
  callbacks: TableActionCallbacks,
): ColumnDef<PortEntry, unknown>[] {
  return [
    columnHelper.accessor("port", {
      header: "Port",
      size: 132,
      sortDescFirst: false,
      cell: (info) => {
        const entry = info.row.original;
        const isFav = callbacks.favorites.has(entry.favoriteKey);
        const displayName =
          entry.docker?.containerName || entry.framework || entry.processName;
        const favLabel = isFav
          ? `Remove :${entry.port} (${displayName}) from Favorites`
          : `Add :${entry.port} (${displayName}) to Favorites`;

        return (
          <div className="flex items-center gap-1.5">
            <button
              type="button"
              title={isFav ? "Remove from Favorites (f)" : "Add to Favorites (f)"}
              aria-label={favLabel}
              aria-pressed={isFav}
              onClick={(e) => {
                e.stopPropagation();
                callbacks.onToggleFavorite(entry);
              }}
              className={`-ml-1 w-6 h-6 rounded-[5px] flex items-center justify-center shrink-0 transition-opacity cursor-pointer ${
                isFav
                  ? "text-amber-500 dark:text-amber-400 opacity-100"
                  : "text-[var(--fg-muted)] opacity-0 group-hover:opacity-100 focus-visible:opacity-100 hover:text-amber-500 dark:hover:text-amber-400"
              }`}
            >
              <Star
                className={`w-3.5 h-3.5 ${isFav ? "fill-current" : ""}`}
              />
            </button>
            <span
              className="w-[7px] h-[7px] rounded-full shrink-0"
              style={{
                backgroundColor: entry.isCoreOs
                  ? "var(--fg-muted)"
                  : "var(--success)",
              }}
              aria-hidden="true"
            />
            <span className="font-mono-tabular font-semibold text-[13px] text-[var(--fg-primary)]">
              :{entry.port}
            </span>
            <span
              className={`font-mono-tabular text-[11px] lowercase ${
                entry.protocol === "udp"
                  ? "text-[var(--warning)] font-medium"
                  : "text-[var(--fg-muted)]"
              }`}
            >
              {entry.protocol}
            </span>
          </div>
        );
      },
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor(
      (row) => row.docker?.containerName || row.framework || row.processName,
      {
        id: "process",
        header: "Process / Stack",
        cell: (info) => {
          const entry = info.row.original;
          const docker = entry.docker;
          const title = docker
            ? docker.containerName
            : entry.framework
              ? entry.framework
              : entry.processName;
          const subtitle = docker
            ? docker.image
            : entry.projectName ||
              (entry.cwd ? shortenPath(entry.cwd, 44) : entry.processName);

          const contextParts: string[] = [];
          if (docker) {
            if (docker.containerPort !== entry.port) {
              contextParts.push(`→ :${docker.containerPort}`);
            }
            if (docker.composeProject) {
              contextParts.push(docker.composeProject);
            } else {
              contextParts.push("docker");
            }
          } else {
            if (entry.runtime) {
              contextParts.push(entry.runtime);
            } else if (
              entry.framework &&
              entry.processName.toLowerCase() !== entry.framework.toLowerCase()
            ) {
              contextParts.push(entry.processName);
            }
            if (entry.serviceManager !== "none") {
              contextParts.push(entry.serviceManager);
            }
          }

          return (
            <div className="min-w-0 py-0.5">
              <div className="flex items-baseline gap-1.5 min-w-0">
                <span className="font-medium text-[13px] text-[var(--fg-primary)] truncate">
                  {title}
                </span>
                {contextParts.length > 0 && (
                  <span className="text-[11.5px] text-[var(--fg-muted)] truncate shrink min-w-0">
                    · {contextParts.join(" · ")}
                  </span>
                )}
              </div>
              <div className="text-[11.5px] text-[var(--fg-muted)] font-mono-tabular truncate">
                {subtitle}
              </div>
            </div>
          );
        },
      },
    ) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor("category", {
      header: "Category",
      size: 96,
      cell: (info) => {
        const cat = info.getValue();
        return (
          <span className="inline-flex items-center gap-1.5 text-[12px] text-[var(--fg-secondary)] whitespace-nowrap">
            <span
              className="w-[6px] h-[6px] rounded-full shrink-0"
              style={{ backgroundColor: categoryDotColor(cat) }}
              aria-hidden="true"
            />
            <span>{categoryLabel(cat)}</span>
          </span>
        );
      },
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor("bindAddress", {
      header: "Bind",
      size: 118,
      cell: (info) => {
        const entry = info.row.original;
        const mergedV6 = hasMergedIpv6(entry.bindAddresses ?? [], entry.bindAddress);
        const fullBinds = formatBindAddresses(
          entry.bindAddresses ?? [],
          entry.bindAddress,
        );
        return (
          <div
            className="inline-flex items-baseline gap-1 whitespace-nowrap"
            title={mergedV6 ? `Bound addresses: ${fullBinds}` : entry.bindAddress}
          >
            <span className="font-mono-tabular text-[12px] text-[var(--fg-secondary)]">
              {entry.bindAddress}
            </span>
            {mergedV6 && (
              <span className="font-mono-tabular text-[10.5px] text-[var(--fg-muted)]">
                +v6
              </span>
            )}
          </div>
        );
      },
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor((row) => row.pid ?? -1, {
      id: "pid",
      header: "PID",
      size: 68,
      cell: (info) => {
        const entry = info.row.original;
        const pids = entryPids(entry);
        const title = pids.length > 1 ? `PIDs: ${pids.join(", ")}` : undefined;
        return (
          <span
            className="font-mono-tabular text-[12px] text-[var(--fg-muted)]"
            title={title}
          >
            {entry.pid ?? "—"}
          </span>
        );
      },
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor("memoryBytes", {
      header: "CPU / RAM",
      size: 114,
      cell: (info) => {
        const entry = info.row.original;
        return (
          <span className="font-mono-tabular text-[12px] text-[var(--fg-secondary)] whitespace-nowrap">
            {formatCpu(entry.cpuPercent)}{" "}
            <span className="text-[var(--fg-muted)]">·</span>{" "}
            {formatMemory(entry.memoryBytes)}
          </span>
        );
      },
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor((row) => row.uptimeSecs ?? -1, {
      id: "uptime",
      header: "Uptime",
      size: 70,
      cell: (info) => (
        <span className="font-mono-tabular text-[12px] text-[var(--fg-muted)]">
          {formatUptime(info.row.original.uptimeSecs)}
        </span>
      ),
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.display({
      id: "actions",
      header: () => <span className="sr-only">Actions</span>,
      size: 152,
      cell: (info) => {
        const entry = info.row.original;
        const pids = entryPids(entry);
        const busy = pids.some((p) => callbacks.busyPids.has(p));
        const killArmed = callbacks.pendingKillId === entry.id;
        const isSelected = callbacks.selectedId === entry.id;
        const actions = entry.availableActions;
        const canOpenBrowser =
          entry.protocol === "tcp" && actions.includes("open_browser");
        const canCopyUrl = actions.includes("copy_url");
        const canStop = pids.length > 0 && actions.includes("stop");
        const canForceKill = pids.length > 0 && actions.includes("force_kill");

        return (
          <div
            className={`flex items-center justify-end gap-0.5 whitespace-nowrap transition-opacity ${
              isSelected || killArmed
                ? "opacity-100"
                : "opacity-0 group-hover:opacity-100 focus-within:opacity-100"
            }`}
            onClick={(e) => e.stopPropagation()}
          >
            {canOpenBrowser && (
              <button
                type="button"
                title="Open in Browser (o)"
                aria-label="Open in Browser"
                onClick={() => callbacks.onOpenBrowser(entry)}
                className="wb-btn w-[26px] h-[26px] flex items-center justify-center text-[var(--fg-muted)] hover:text-[var(--fg-primary)] cursor-pointer shrink-0"
              >
                <ExternalLink className="w-3.5 h-3.5" />
              </button>
            )}

            {canCopyUrl && (
              <button
                type="button"
                title="Copy URL (c)"
                aria-label="Copy URL"
                onClick={() => callbacks.onCopyUrl(entry)}
                className="wb-btn w-[26px] h-[26px] flex items-center justify-center text-[var(--fg-muted)] hover:text-[var(--fg-primary)] cursor-pointer shrink-0"
              >
                <Copy className="w-3.5 h-3.5" />
              </button>
            )}

            {canStop && (
              <button
                type="button"
                disabled={busy}
                title="Graceful Stop (SIGTERM) (x)"
                aria-label="Graceful Stop"
                onClick={() => callbacks.onStopProcess(entry)}
                className="wb-btn w-[26px] h-[26px] flex items-center justify-center text-[var(--fg-muted)] hover:text-[var(--warning)] disabled:opacity-40 cursor-pointer shrink-0"
              >
                <Square className="w-3.5 h-3.5" />
              </button>
            )}

            {canForceKill &&
              (killArmed ? (
                <button
                  type="button"
                  disabled={busy}
                  title="Click again to send SIGKILL"
                  onClick={() => callbacks.onForceKillClick(entry)}
                  className="wb-btn-destructive h-6 px-2 text-[11px] font-medium cursor-pointer shrink-0 whitespace-nowrap"
                >
                  Kill?
                </button>
              ) : (
                <button
                  type="button"
                  disabled={busy}
                  title="Force Kill (SIGKILL)"
                  aria-label="Force Kill"
                  onClick={() => callbacks.onForceKillClick(entry)}
                  className="wb-btn w-[26px] h-[26px] flex items-center justify-center text-[var(--fg-muted)] hover:text-[var(--destructive)] disabled:opacity-40 cursor-pointer shrink-0"
                >
                  <Zap className="w-3.5 h-3.5" />
                </button>
              ))}
          </div>
        );
      },
    }) as ColumnDef<PortEntry, unknown>,
  ];
}
