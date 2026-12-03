import { useEffect, useState, type ComponentType } from "react";
import {
  Boxes,
  Code2,
  Container,
  Cpu,
  Layers,
  Monitor,
  Moon,
  Server,
  Star,
  Sun,
  Waypoints,
} from "lucide-react";
import appIcon from "../assets/icon.png";
import type { FilterChip, SnapshotCounts, ThemeMode } from "../types/port";
import { formatRelativeAge } from "../utils/format";

interface SidebarProps {
  activeChip: FilterChip;
  onChipChange: (chip: FilterChip) => void;
  counts: SnapshotCounts;
  favoritesCount: number;
  timestampMs: number;
  error: string | null;
  theme: ThemeMode;
  onSetTheme: (theme: ThemeMode) => void;
  previewMode: boolean;
}

interface NavItem {
  id: FilterChip;
  label: string;
  count: number;
  icon: ComponentType<{ className?: string }>;
  dotColor?: string;
}

export function Sidebar({
  activeChip,
  onChipChange,
  counts,
  favoritesCount,
  timestampMs,
  error,
  theme,
  onSetTheme,
  previewMode,
}: SidebarProps) {
  const [, setTick] = useState(0);

  // Keep relative timestamp fresh locally so App/PortTable don't re-render every second
  useEffect(() => {
    const id = window.setInterval(() => setTick((t) => t + 1), 1000);
    return () => window.clearInterval(id);
  }, []);

  const primaryItems: NavItem[] = [
    { id: "all", label: "All Ports", count: counts.totalVisible, icon: Layers },
    { id: "favorites", label: "Favorites", count: favoritesCount, icon: Star },
  ];

  const categoryItems: NavItem[] = [
    { id: "dev", label: "Dev", count: counts.dev, icon: Code2, dotColor: "var(--accent)" },
    { id: "docker", label: "Docker", count: counts.docker, icon: Container, dotColor: "#0ea5e9" },
    { id: "service", label: "Services", count: counts.services, icon: Server, dotColor: "#f59e0b" },
    { id: "tunnel", label: "Tunnels", count: counts.tunnels, icon: Waypoints, dotColor: "#8b5cf6" },
    { id: "third_party", label: "3rd-Party", count: counts.thirdParty, icon: Boxes, dotColor: "#10b981" },
  ];

  const systemItem: NavItem = {
    id: "system",
    label: "System",
    count: counts.system,
    icon: Cpu,
  };

  const renderNavItem = (item: NavItem) => {
    const active = activeChip === item.id;
    const Icon = item.icon;
    return (
      <button
        key={item.id}
        type="button"
        onClick={() => onChipChange(item.id)}
        aria-current={active ? "page" : undefined}
        className={`relative w-full h-[30px] px-2.5 rounded-[6px] text-[12.5px] flex items-center gap-2 transition-colors cursor-pointer ${
          active
            ? "bg-[var(--bg-active)] text-[var(--fg-primary)] font-medium"
            : "text-[var(--fg-secondary)] hover:bg-[var(--bg-hover)] hover:text-[var(--fg-primary)]"
        }`}
      >
        {active && (
          <span
            className="absolute left-0 top-1.5 bottom-1.5 w-[2px] rounded-full bg-[var(--accent)]"
            aria-hidden="true"
          />
        )}
        <Icon
          className={`w-[14px] h-[14px] shrink-0 ${
            active
              ? "text-[var(--accent)]"
              : "text-[var(--fg-muted)]"
          }`}
        />
        <span className="truncate">{item.label}</span>
        {item.dotColor && !active && item.count > 0 && (
          <span
            className="w-[5px] h-[5px] rounded-full shrink-0 opacity-75"
            style={{ backgroundColor: item.dotColor }}
            aria-hidden="true"
          />
        )}
        <span
          className={`ml-auto font-mono-tabular text-[11px] ${
            active ? "text-[var(--fg-primary)]" : "text-[var(--fg-muted)]"
          }`}
        >
          {item.count}
        </span>
      </button>
    );
  };

  const themeOptions: Array<{
    mode: ThemeMode;
    label: string;
    icon: ComponentType<{ className?: string }>;
  }> = [
    { mode: "system", label: "System", icon: Monitor },
    { mode: "light", label: "Light", icon: Sun },
    { mode: "dark", label: "Dark", icon: Moon },
  ];

  return (
    <aside
      aria-label="Navigation sidebar"
      className="w-[204px] shrink-0 h-full flex flex-col bg-[var(--bg-sidebar)] border-r border-[var(--border-subtle)] select-none"
    >
      {/* Brand Header */}
      <div className="h-[48px] px-3.5 flex items-center gap-2 shrink-0 border-b border-[var(--border-subtle)]">
        <img
          src={appIcon}
          alt=""
          aria-hidden="true"
          draggable={false}
          className="w-[22px] h-[22px] rounded-[6px] object-contain shrink-0"
        />
        <span className="text-[13.5px] font-semibold tracking-[-0.015em] text-[var(--fg-primary)]">
          <span className="text-[var(--accent)]">i</span>Port
        </span>
        {previewMode && (
          <span className="ml-auto text-[10px] font-medium px-1.5 py-0.5 rounded-[4px] bg-[var(--bg-subtle)] text-[var(--fg-muted)] border border-[var(--border-subtle)]">
            Preview
          </span>
        )}
      </div>

      {/* Navigation */}
      <nav
        aria-label="Port views"
        className="flex-1 min-h-0 overflow-y-auto px-2 py-2.5 flex flex-col"
      >
        <div className="flex flex-col gap-0.5">
          {primaryItems.map(renderNavItem)}
        </div>

        <div className="px-2.5 pt-4 pb-1 text-[10.5px] font-medium uppercase tracking-[0.06em] text-[var(--fg-muted)]">
          Categories
        </div>
        <div className="flex flex-col gap-0.5">
          {categoryItems.map(renderNavItem)}
        </div>

        <div className="my-2.5 mx-1.5 h-px bg-[var(--border-subtle)]" />

        <div className="flex flex-col gap-0.5">
          {renderNavItem(systemItem)}
        </div>
      </nav>

      {/* Footer: Live Status + Theme Switcher */}
      <div className="mt-auto p-3 border-t border-[var(--border-subtle)] flex flex-col gap-2.5 shrink-0">
        <div className="flex flex-col gap-0.5 px-0.5">
          <div className="flex items-center gap-1.5 text-[11.5px] text-[var(--fg-secondary)]">
            <span
              className="w-[7px] h-[7px] rounded-full shrink-0"
              style={{
                backgroundColor: error
                  ? "var(--destructive)"
                  : "var(--success)",
              }}
              aria-hidden="true"
            />
            <span className="font-mono-tabular font-medium text-[var(--fg-primary)]">
              {counts.totalVisible} active
            </span>
            <span className="text-[var(--fg-muted)]">·</span>
            <span className="font-mono-tabular text-[11px] text-[var(--fg-muted)] truncate">
              {formatRelativeAge(timestampMs)}
            </span>
          </div>
          {error && (
            <div
              title={error}
              className="text-[11px] text-[var(--destructive)] truncate pl-3"
            >
              {error}
            </div>
          )}
        </div>

        {/* 3-way Segmented Theme Switcher */}
        <div
          role="radiogroup"
          aria-label="Theme"
          className="grid grid-cols-3 gap-0.5 p-0.5 rounded-[7px] bg-[var(--bg-subtle)] border border-[var(--border-subtle)]"
        >
          {themeOptions.map((opt) => {
            const active = theme === opt.mode;
            const Icon = opt.icon;
            return (
              <button
                key={opt.mode}
                type="button"
                role="radio"
                aria-checked={active}
                title={`Theme: ${opt.label}`}
                onClick={() => onSetTheme(opt.mode)}
                className={`h-[24px] rounded-[5px] flex items-center justify-center gap-1 text-[11px] transition-all cursor-pointer ${
                  active
                    ? "bg-[var(--bg-elevated)] text-[var(--fg-primary)] font-medium shadow-[var(--shadow-elevated)]"
                    : "text-[var(--fg-muted)] hover:text-[var(--fg-secondary)]"
                }`}
              >
                <Icon className="w-3 h-3 shrink-0" />
                <span className="sr-only">{opt.label}</span>
              </button>
            );
          })}
        </div>
      </div>
    </aside>
  );
}
