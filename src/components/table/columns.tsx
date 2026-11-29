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

function categoryBadgeStyle(category: PortEntry["category"]): string {
  switch (category) {
    case "dev":
      return "bg-[var(--accent-soft-bg)] text-[var(--accent-bg-color)]";
    case "docker":
      return "bg-sky-500/12 text-sky-700 dark:text-sky-400";
    case "service":
      return "bg-amber-500/12 text-amber-700 dark:text-amber-300";
    case "tunnel":
      return "bg-purple-500/12 text-purple-700 dark:text-purple-300";
    case "third_party":
      return "bg-emerald-500/12 text-emerald-700 dark:text-emerald-400";
    case "system":
      return "bg-[var(--entry-bg-color)] text-[var(--muted-fg-color)]";
  }
}

export function buildPortColumns(
  callbacks: TableActionCallbacks,
): ColumnDef<PortEntry, unknown>[] {
  return [
    columnHelper.accessor("port", {
      header: "Port",
      size: 140,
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
                  : "text-[var(--subtle-fg-color)] opacity-35 group-hover:opacity-100 focus-visible:opacity-100 hover:text-amber-500 dark:hover:text-amber-400"
              }`}
            >
              <Star
                className={`w-3.5 h-3.5 ${isFav ? "fill-current" : ""}`}
              />
            </button>
            <span
              className="w-2 h-2 rounded-full shrink-0"
              style={{
                backgroundColor: entry.isCoreOs
                  ? "var(--subtle-fg-color)"
                  : "var(--success-color)",
              }}
              aria-hidden="true"
            />
            <span className="font-mono-tabular font-semibold text-[13px] text-[var(--window-fg-color)]">
              :{entry.port}
            </span>
            <span className="font-mono-tabular text-[10.5px] uppercase px-1 py-0.5 rounded-[4px] bg-[var(--entry-bg-color)] text-[var(--muted-fg-color)]">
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
              (entry.cwd ? shortenPath(entry.cwd, 42) : entry.processName);
          const showProcessTag =
            !docker &&
            Boolean(entry.framework) &&
            entry.processName.toLowerCase() !== entry.framework?.toLowerCase();

          return (
            <div className="min-w-0 py-0.5">
              <div className="flex items-center gap-1.5 min-w-0">
                <span className="font-medium text-[13px] text-[var(--window-fg-color)] truncate">
                  {title}
                </span>
                {docker && docker.containerPort !== entry.port && (
                  <span className="font-mono-tabular text-[11px] px-1.5 py-0.25 rounded-[4px] bg-[var(--entry-bg-color)] text-[var(--muted-fg-color)] shrink-0">
                    → :{docker.containerPort}
                  </span>
                )}
                {docker?.composeProject && (
                  <span className="text-[11px] px-1.5 py-0.25 rounded-[4px] bg-[var(--entry-bg-color)] text-[var(--muted-fg-color)] shrink-0">
                    {docker.composeProject}
                  </span>
                )}
                {entry.runtime && (
                  <span className="text-[11px] px-1.5 py-0.25 rounded-[4px] bg-[var(--entry-bg-color)] text-[var(--muted-fg-color)] shrink-0">
                    {entry.runtime}
                  </span>
                )}
                {showProcessTag && (
                  <span className="font-mono-tabular text-[11px] text-[var(--subtle-fg-color)] truncate">
                    {entry.processName}
                  </span>
                )}
                {entry.serviceManager !== "none" && (
                  <span className="text-[10.5px] uppercase px-1.5 py-0.25 rounded-[4px] bg-[var(--entry-bg-color)] text-[var(--muted-fg-color)] shrink-0">
                    {entry.serviceManager}
                  </span>
                )}
              </div>
              <div className="text-[11.5px] text-[var(--muted-fg-color)] truncate">
                {subtitle}
              </div>
            </div>
          );
        },
      },
    ) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor("category", {
      header: "Category",
      size: 90,
      cell: (info) => {
        const cat = info.getValue();
        return (
          <span
            className={`inline-flex items-center px-2 py-0.5 rounded-[5px] text-[11px] font-medium whitespace-nowrap ${categoryBadgeStyle(cat)}`}
          >
            {categoryLabel(cat)}
          </span>
        );
      },
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor("bindAddress", {
      header: "Bind",
      size: 120,
      cell: (info) => {
        const entry = info.row.original;
        const mergedV6 = hasMergedIpv6(entry.bindAddresses ?? [], entry.bindAddress);
        const fullBinds = formatBindAddresses(entry.bindAddresses ?? [], entry.bindAddress);
        return (
          <div
            className="inline-flex items-center gap-1 whitespace-nowrap"
            title={mergedV6 ? `Bound addresses: ${fullBinds}` : entry.bindAddress}
          >
            <span className="font-mono-tabular text-[12px] text-[var(--muted-fg-color)]">
              {entry.bindAddress}
            </span>
            {mergedV6 && (
              <span className="font-mono-tabular text-[10px] font-medium px-1 py-0.25 rounded-[4px] bg-[var(--entry-bg-color)] text-[var(--subtle-fg-color)]">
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
      size: 64,
      cell: (info) => {
        const entry = info.row.original;
        const pids = entryPids(entry);
        const title = pids.length > 1 ? `PIDs: ${pids.join(", ")}` : undefined;
        return (
          <span
            className="font-mono-tabular text-[12px] text-[var(--muted-fg-color)]"
            title={title}
          >
            {entry.pid ?? "—"}
          </span>
        );
      },
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor("memoryBytes", {
      header: "CPU / RAM",
      size: 110,
      cell: (info) => {
        const entry = info.row.original;
        return (
          <span className="font-mono-tabular text-[12px] text-[var(--muted-fg-color)] whitespace-nowrap">
            {formatCpu(entry.cpuPercent)} · {formatMemory(entry.memoryBytes)}
          </span>
        );
      },
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.accessor((row) => row.uptimeSecs ?? -1, {
      id: "uptime",
      header: "Uptime",
      size: 68,
      cell: (info) => (
        <span className="font-mono-tabular text-[12px] text-[var(--muted-fg-color)]">
          {formatUptime(info.row.original.uptimeSecs)}
        </span>
      ),
    }) as ColumnDef<PortEntry, unknown>,

    columnHelper.display({
      id: "actions",
      header: () => <span className="sr-only">Actions</span>,
      size: 136,
      cell: (info) => {
        const entry = info.row.original;
        const pids = entryPids(entry);
        const busy = pids.some((p) => callbacks.busyPids.has(p));
        const killArmed = callbacks.pendingKillId === entry.id;
        const actions = entry.availableActions;
        const canOpenBrowser =
          entry.protocol === "tcp" && actions.includes("open_browser");
        const canCopyUrl = actions.includes("copy_url");
        const canStop = pids.length > 0 && actions.includes("stop");
        const canForceKill = pids.length > 0 && actions.includes("force_kill");

        return (
          <div
            className="flex items-center justify-end gap-0.5"
            onClick={(e) => e.stopPropagation()}
          >
            {canOpenBrowser && (
              <button
                type="button"
                title="Open in Browser (o)"
                aria-label="Open in Browser"
                onClick={() => callbacks.onOpenBrowser(entry)}
                className="adw-flat-btn w-7 h-7 flex items-center justify-center text-[var(--muted-fg-color)] hover:text-[var(--window-fg-color)] cursor-pointer"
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
                className="adw-flat-btn w-7 h-7 flex items-center justify-center text-[var(--muted-fg-color)] hover:text-[var(--window-fg-color)] cursor-pointer"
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
                className="adw-flat-btn w-7 h-7 flex items-center justify-center text-[var(--muted-fg-color)] hover:text-[var(--warning-color)] disabled:opacity-40 cursor-pointer"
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
                  className="adw-destructive-btn h-6 px-2 text-[11px] font-medium cursor-pointer"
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
                  className="adw-flat-btn w-7 h-7 flex items-center justify-center text-[var(--muted-fg-color)] hover:text-[var(--destructive-bg-color)] disabled:opacity-40 cursor-pointer"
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
