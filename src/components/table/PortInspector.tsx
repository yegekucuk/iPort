import {
  Copy,
  ExternalLink,
  FolderOpen,
  Square,
  Star,
  X,
  Zap,
} from "lucide-react";
import type { PortEntry } from "../../types/port";
import { categoryLabel } from "../../utils/filter";
import {
  buildPortUrl,
  entryPids,
  formatBindAddresses,
  formatCpu,
  formatMemory,
  formatUptime,
  hasMergedIpv6,
} from "../../utils/format";
import { categoryDotColor } from "./columns";

interface PortInspectorProps {
  entry: PortEntry;
  isFavorite: boolean;
  pendingKillId: string | null;
  busyPids: Set<number>;
  onClose: () => void;
  onToggleFavorite: (entry: PortEntry) => void;
  onCopyText: (text: string, label: string) => void;
  onOpenBrowser: (entry: PortEntry) => void;
  onRevealFolder: (path: string) => void;
  onStopProcess: (entry: PortEntry) => void;
  onForceKillClick: (entry: PortEntry) => void;
}

interface TechBlockProps {
  label: string;
  value: string;
  copyLabel?: string;
  onCopy?: () => void;
}

function TechBlock({ label, value, copyLabel, onCopy }: TechBlockProps) {
  return (
    <div className="flex flex-col gap-1">
      <div className="flex items-center justify-between gap-2">
        <span className="text-[10.5px] font-medium uppercase tracking-[0.05em] text-[var(--fg-muted)]">
          {label}
        </span>
        {onCopy && (
          <button
            type="button"
            onClick={onCopy}
            title={`Copy ${copyLabel ?? label.toLowerCase()}`}
            className="wb-btn h-5 px-1.5 text-[11px] text-[var(--fg-muted)] hover:text-[var(--fg-primary)] flex items-center gap-1 cursor-pointer"
          >
            <Copy className="w-3 h-3" />
            <span>Copy</span>
          </button>
        )}
      </div>
      <div className="bg-[var(--bg-subtle)] border border-[var(--border-subtle)] rounded-[7px] px-2.5 py-2 text-[11.5px] font-mono-tabular text-[var(--fg-primary)] break-all selectable-text leading-relaxed">
        {value}
      </div>
    </div>
  );
}

export function PortInspector({
  entry,
  isFavorite,
  pendingKillId,
  busyPids,
  onClose,
  onToggleFavorite,
  onCopyText,
  onOpenBrowser,
  onRevealFolder,
  onStopProcess,
  onForceKillClick,
}: PortInspectorProps) {
  const pids = entryPids(entry);
  const busy = pids.some((p) => busyPids.has(p));
  const killArmed = pendingKillId === entry.id;
  const url = buildPortUrl(entry.port, entry.bindAddress);
  const mergedV6 = hasMergedIpv6(entry.bindAddresses ?? [], entry.bindAddress);
  const fullBinds = formatBindAddresses(
    entry.bindAddresses ?? [],
    entry.bindAddress,
  );
  const pidDisplay = pids.length > 0 ? pids.join(", ") : "—";
  const actions = entry.availableActions;
  const canOpenBrowser =
    entry.protocol === "tcp" && actions.includes("open_browser");
  const canCopyUrl = actions.includes("copy_url");
  const canRevealFolder =
    Boolean(entry.cwd) && actions.includes("reveal_folder");
  const canStop = pids.length > 0 && actions.includes("stop");
  const canForceKill = pids.length > 0 && actions.includes("force_kill");

  const displayName =
    entry.docker?.containerName || entry.framework || entry.processName;

  return (
    <aside
      aria-label="Port inspector"
      className="w-[344px] shrink-0 h-full bg-[var(--bg-elevated)] border-l border-[var(--border-subtle)] flex flex-col overflow-y-auto wb-inspector-enter"
    >
      {/* Header */}
      <div className="px-4 pt-3.5 pb-3 border-b border-[var(--border-subtle)] shrink-0">
        <div className="flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 min-w-0">
            <span
              className="w-2 h-2 rounded-full shrink-0"
              style={{
                backgroundColor: entry.isCoreOs
                  ? "var(--fg-muted)"
                  : "var(--success)",
              }}
              aria-hidden="true"
            />
            <span className="font-mono-tabular text-[20px] font-semibold tracking-[-0.02em] text-[var(--fg-primary)] leading-none">
              :{entry.port}
            </span>
            <span
              className={`font-mono-tabular text-[11.5px] uppercase ${
                entry.protocol === "udp"
                  ? "text-[var(--warning)] font-medium"
                  : "text-[var(--fg-muted)]"
              }`}
            >
              {entry.protocol}
            </span>
          </div>

          <button
            type="button"
            onClick={onClose}
            title="Close inspector (Esc)"
            aria-label="Close inspector"
            className="wb-btn w-7 h-7 flex items-center justify-center text-[var(--fg-muted)] hover:text-[var(--fg-primary)] cursor-pointer shrink-0"
          >
            <X className="w-4 h-4" />
          </button>
        </div>

        <div className="mt-2 flex flex-col gap-0.5 min-w-0">
          <div className="text-[13px] font-medium text-[var(--fg-primary)] truncate">
            {displayName}
            {entry.runtime && !entry.docker && (
              <span className="font-normal text-[var(--fg-muted)]">
                {" "}
                · {entry.runtime}
              </span>
            )}
          </div>
          <div className="flex items-center gap-1.5 text-[12px] text-[var(--fg-secondary)] min-w-0">
            <span
              className="w-[6px] h-[6px] rounded-full shrink-0"
              style={{ backgroundColor: categoryDotColor(entry.category) }}
              aria-hidden="true"
            />
            <span className="shrink-0">{categoryLabel(entry.category)}</span>
            {entry.projectName && (
              <>
                <span className="text-[var(--fg-muted)]">·</span>
                <span className="text-[var(--fg-muted)] truncate">
                  {entry.projectName}
                </span>
              </>
            )}
          </div>
        </div>
      </div>

      {/* Primary Action Bar */}
      <div className="px-4 py-3 border-b border-[var(--border-subtle)] flex flex-col gap-2 shrink-0">
        <div className="flex items-center gap-1.5 flex-wrap">
          {canOpenBrowser && (
            <button
              type="button"
              onClick={() => onOpenBrowser(entry)}
              title="Open in Browser (o)"
              className="wb-btn-accent flex-1 min-w-[120px] h-[30px] px-2.5 text-[12px] font-medium flex items-center justify-center gap-1.5 cursor-pointer"
            >
              <ExternalLink className="w-3.5 h-3.5 shrink-0" />
              <span>Open Browser</span>
            </button>
          )}

          {canCopyUrl && (
            <button
              type="button"
              onClick={() => onCopyText(url, "URL")}
              title={`Copy ${url} (c)`}
              className="wb-btn-subtle h-[30px] px-2.5 text-[12px] text-[var(--fg-primary)] flex items-center justify-center gap-1.5 cursor-pointer"
            >
              <Copy className="w-3.5 h-3.5 shrink-0 text-[var(--fg-secondary)]" />
              <span>Copy URL</span>
            </button>
          )}

          {canRevealFolder && (
            <button
              type="button"
              onClick={() => onRevealFolder(entry.cwd!)}
              title="Open working directory"
              className="wb-btn-subtle h-[30px] px-2.5 text-[12px] text-[var(--fg-primary)] flex items-center justify-center gap-1.5 cursor-pointer"
            >
              <FolderOpen className="w-3.5 h-3.5 shrink-0 text-[var(--fg-secondary)]" />
              <span>Files</span>
            </button>
          )}

          <button
            type="button"
            onClick={() => onToggleFavorite(entry)}
            title={
              isFavorite ? "Remove from Favorites (f)" : "Add to Favorites (f)"
            }
            aria-label={
              isFavorite ? "Remove from Favorites" : "Add to Favorites"
            }
            aria-pressed={isFavorite}
            className={`wb-btn-subtle h-[30px] w-[30px] flex items-center justify-center cursor-pointer shrink-0 ${
              isFavorite
                ? "text-amber-500 dark:text-amber-400"
                : "text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
            }`}
          >
            <Star
              className={`w-3.5 h-3.5 ${isFavorite ? "fill-current" : ""}`}
            />
          </button>
        </div>

        {(canStop || canForceKill) && (
          <div className="grid grid-cols-2 gap-1.5">
            {canStop && (
              <button
                type="button"
                disabled={busy}
                onClick={() => onStopProcess(entry)}
                title="Graceful Stop (SIGTERM) (x)"
                className="wb-btn-subtle h-[30px] px-2.5 text-[12px] text-[var(--fg-primary)] hover:text-[var(--warning)] flex items-center justify-center gap-1.5 disabled:opacity-40 cursor-pointer"
              >
                <Square className="w-3 h-3 shrink-0" />
                <span>Stop</span>
              </button>
            )}

            {canForceKill && (
              <button
                type="button"
                disabled={busy}
                onClick={() => onForceKillClick(entry)}
                title={
                  killArmed
                    ? "Click again to send SIGKILL"
                    : "Force Kill (SIGKILL)"
                }
                className={`h-[30px] px-2.5 text-[12px] font-medium flex items-center justify-center gap-1.5 disabled:opacity-40 cursor-pointer ${
                  killArmed
                    ? "wb-btn-destructive"
                    : "wb-btn-subtle text-[var(--destructive)]"
                }`}
              >
                <Zap className="w-3.5 h-3.5 shrink-0" />
                <span>{killArmed ? "Confirm Kill?" : "Force Kill"}</span>
              </button>
            )}
          </div>
        )}
      </div>

      {/* 2x2 Compact Metrics Grid */}
      <div className="px-4 py-3 border-b border-[var(--border-subtle)] shrink-0">
        <div className="grid grid-cols-2 gap-2">
          <div className="bg-[var(--bg-subtle)] rounded-[8px] border border-[var(--border-subtle)] px-2.5 py-2">
            <div className="text-[10.5px] uppercase tracking-[0.04em] text-[var(--fg-muted)]">
              CPU
            </div>
            <div className="mt-0.5 font-mono-tabular text-[13px] font-medium text-[var(--fg-primary)]">
              {formatCpu(entry.cpuPercent)}
            </div>
          </div>

          <div className="bg-[var(--bg-subtle)] rounded-[8px] border border-[var(--border-subtle)] px-2.5 py-2">
            <div className="text-[10.5px] uppercase tracking-[0.04em] text-[var(--fg-muted)]">
              Memory
            </div>
            <div className="mt-0.5 font-mono-tabular text-[13px] font-medium text-[var(--fg-primary)]">
              {formatMemory(entry.memoryBytes)}
            </div>
          </div>

          <div className="bg-[var(--bg-subtle)] rounded-[8px] border border-[var(--border-subtle)] px-2.5 py-2">
            <div className="text-[10.5px] uppercase tracking-[0.04em] text-[var(--fg-muted)]">
              Uptime
            </div>
            <div className="mt-0.5 font-mono-tabular text-[13px] font-medium text-[var(--fg-primary)]">
              {formatUptime(entry.uptimeSecs)}
            </div>
          </div>

          <div
            className="bg-[var(--bg-subtle)] rounded-[8px] border border-[var(--border-subtle)] px-2.5 py-2 min-w-0"
            title={fullBinds}
          >
            <div className="text-[10.5px] uppercase tracking-[0.04em] text-[var(--fg-muted)]">
              Bind
            </div>
            <div className="mt-0.5 font-mono-tabular text-[13px] font-medium text-[var(--fg-primary)] truncate">
              {entry.bindAddress}
              {mergedV6 && (
                <span className="text-[10.5px] font-normal text-[var(--fg-muted)] ml-1">
                  +v6
                </span>
              )}
            </div>
          </div>
        </div>
      </div>

      {/* Technical Details */}
      <div className="px-4 py-3.5 flex flex-col gap-3.5">
        {entry.docker && (
          <div className="flex flex-col gap-2">
            <TechBlock
              label="Docker Image"
              value={entry.docker.image}
              copyLabel="image"
              onCopy={() => onCopyText(entry.docker!.image, "image")}
            />
            <div className="bg-[var(--bg-subtle)] border border-[var(--border-subtle)] rounded-[7px] px-2.5 py-2 flex flex-col gap-1 text-[11.5px] font-mono-tabular">
              <div className="flex items-center justify-between gap-2">
                <span className="text-[var(--fg-muted)]">Mapping</span>
                <span className="text-[var(--fg-primary)]">
                  :{entry.port} → :{entry.docker.containerPort}/{entry.protocol}
                </span>
              </div>
              {entry.docker.composeProject && (
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[var(--fg-muted)]">Compose</span>
                  <span className="text-[var(--fg-primary)] truncate">
                    {entry.docker.composeProject}
                    {entry.docker.composeService
                      ? ` / ${entry.docker.composeService}`
                      : ""}
                  </span>
                </div>
              )}
              {entry.docker.status && (
                <div className="flex items-center justify-between gap-2">
                  <span className="text-[var(--fg-muted)]">Status</span>
                  <span className="text-[var(--fg-secondary)] truncate">
                    {entry.docker.status}
                  </span>
                </div>
              )}
            </div>
          </div>
        )}

        <TechBlock
          label="Command"
          value={entry.commandLine || entry.processName}
          copyLabel="command"
          onCopy={() =>
            onCopyText(entry.commandLine || entry.processName, "command")
          }
        />

        {entry.cwd && (
          <TechBlock
            label="Working Dir"
            value={entry.cwd}
            copyLabel="working directory"
            onCopy={() => onCopyText(entry.cwd!, "working directory")}
          />
        )}

        {entry.exePath && (
          <TechBlock
            label="Executable"
            value={entry.exePath}
            copyLabel="executable path"
            onCopy={() => onCopyText(entry.exePath!, "executable")}
          />
        )}

        {/* Process Metadata */}
        <div className="flex flex-col gap-1">
          <span className="text-[10.5px] font-medium uppercase tracking-[0.05em] text-[var(--fg-muted)]">
            Process
          </span>
          <div className="bg-[var(--bg-subtle)] border border-[var(--border-subtle)] rounded-[7px] px-2.5 py-2 flex flex-col gap-1 text-[11.5px] font-mono-tabular">
            <div className="flex items-center justify-between gap-2">
              <span className="text-[var(--fg-muted)]">Name</span>
              <span className="text-[var(--fg-primary)] truncate selectable-text">
                {entry.processName}
              </span>
            </div>
            <div className="flex items-center justify-between gap-2">
              <span className="text-[var(--fg-muted)]">PID</span>
              <span className="text-[var(--fg-primary)] selectable-text">
                {pidDisplay}
              </span>
            </div>
            <div className="flex items-center justify-between gap-2">
              <span className="text-[var(--fg-muted)]">PPID</span>
              <span className="text-[var(--fg-secondary)] selectable-text">
                {entry.ppid ?? "—"}
              </span>
            </div>
            <div className="flex items-center justify-between gap-2">
              <span className="text-[var(--fg-muted)]">State</span>
              <span className="text-[var(--fg-secondary)]">{entry.state}</span>
            </div>
            {entry.serviceManager !== "none" && (
              <div className="flex items-center justify-between gap-2">
                <span className="text-[var(--fg-muted)]">Manager</span>
                <span className="text-[var(--fg-secondary)]">
                  {entry.serviceManager}
                </span>
              </div>
            )}
            {mergedV6 && (
              <div className="flex items-center justify-between gap-2">
                <span className="text-[var(--fg-muted)]">Binds</span>
                <span className="text-[var(--fg-secondary)] truncate selectable-text">
                  {fullBinds}
                </span>
              </div>
            )}
          </div>
        </div>
      </div>
    </aside>
  );
}
