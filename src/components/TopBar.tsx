import { useEffect, useRef, useState, type RefObject } from "react";
import { HelpCircle, RefreshCw, Search, X } from "lucide-react";
import type { FilterChip } from "../types/port";

interface TopBarProps {
  searchInputRef: RefObject<HTMLInputElement | null>;
  searchQuery: string;
  onSearchChange: (q: string) => void;
  activeChip: FilterChip;
  visibleCount: number;
  isRefreshing: boolean;
  onRefresh: () => void;
}

const VIEW_TITLES: Record<FilterChip, string> = {
  all: "All Ports",
  favorites: "Favorites",
  dev: "Dev",
  docker: "Docker",
  service: "Services",
  tunnel: "Tunnels",
  third_party: "3rd-Party",
  system: "System",
};

const SHORTCUTS: Array<{ keys: string[]; label: string }> = [
  { keys: ["/"], label: "Focus search" },
  { keys: ["↑", "↓"], label: "Select port" },
  { keys: ["Esc"], label: "Clear search / close panel" },
  { keys: ["f"], label: "Toggle favorite" },
  { keys: ["o"], label: "Open in browser" },
  { keys: ["c"], label: "Copy URL" },
  { keys: ["x"], label: "Graceful stop (SIGTERM)" },
  { keys: ["r"], label: "Refresh now" },
];

export function TopBar({
  searchInputRef,
  searchQuery,
  onSearchChange,
  activeChip,
  visibleCount,
  isRefreshing,
  onRefresh,
}: TopBarProps) {
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const popoverRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (!shortcutsOpen) return;

    const handleMouseDown = (event: MouseEvent) => {
      if (
        popoverRef.current &&
        !popoverRef.current.contains(event.target as Node)
      ) {
        setShortcutsOpen(false);
      }
    };

    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.stopPropagation();
        setShortcutsOpen(false);
      }
    };

    document.addEventListener("mousedown", handleMouseDown);
    window.addEventListener("keydown", handleKeyDown, true);
    return () => {
      document.removeEventListener("mousedown", handleMouseDown);
      window.removeEventListener("keydown", handleKeyDown, true);
    };
  }, [shortcutsOpen]);

  return (
    <header className="h-[48px] shrink-0 px-4 border-b border-[var(--border-subtle)] bg-[var(--bg-canvas)] flex items-center gap-3">
      {/* Active View Title */}
      <div className="flex items-baseline gap-2 shrink-0 min-w-0">
        <h1 className="text-[13.5px] font-semibold tracking-[-0.015em] text-[var(--fg-primary)] truncate">
          {VIEW_TITLES[activeChip]}
        </h1>
        <span className="font-mono-tabular text-[11.5px] text-[var(--fg-muted)]">
          {visibleCount}
        </span>
      </div>

      {/* Search Input */}
      <div className="flex-1 max-w-md ml-auto relative flex items-center">
        <Search
          className="w-3.5 h-3.5 text-[var(--fg-muted)] absolute left-2.5 pointer-events-none"
          aria-hidden="true"
        />
        <input
          ref={searchInputRef}
          type="text"
          value={searchQuery}
          onChange={(e) => onSearchChange(e.target.value)}
          placeholder="Search port, process, framework, path…"
          aria-label="Search ports"
          className="w-full h-[30px] pl-8 pr-9 rounded-[7px] bg-[var(--bg-subtle)] focus:bg-[var(--bg-elevated)] border border-[var(--border-subtle)] focus:border-[var(--border-default)] text-[12.5px] text-[var(--fg-primary)] placeholder:text-[var(--fg-muted)] transition-colors"
        />
        {searchQuery ? (
          <button
            type="button"
            onClick={() => onSearchChange("")}
            title="Clear search (Esc)"
            aria-label="Clear search"
            className="wb-btn absolute right-1 w-6 h-6 flex items-center justify-center text-[var(--fg-muted)] hover:text-[var(--fg-primary)] cursor-pointer"
          >
            <X className="w-3.5 h-3.5" />
          </button>
        ) : (
          <kbd className="wb-kbd absolute right-1.5 pointer-events-none">/</kbd>
        )}
      </div>

      {/* Right Actions */}
      <div className="flex items-center gap-1 shrink-0">
        <button
          type="button"
          onClick={onRefresh}
          title="Refresh ports now (r)"
          aria-label="Refresh ports"
          className="wb-btn w-[30px] h-[30px] flex items-center justify-center text-[var(--fg-secondary)] hover:text-[var(--fg-primary)] cursor-pointer"
        >
          <RefreshCw
            className={`w-3.5 h-3.5 ${isRefreshing ? "animate-spin" : ""}`}
          />
        </button>

        <div ref={popoverRef} className="relative">
          <button
            type="button"
            onClick={() => setShortcutsOpen((open) => !open)}
            title="Keyboard shortcuts"
            aria-label="Keyboard shortcuts"
            aria-expanded={shortcutsOpen}
            className={`wb-btn w-[30px] h-[30px] flex items-center justify-center cursor-pointer ${
              shortcutsOpen
                ? "bg-[var(--bg-active)] text-[var(--fg-primary)]"
                : "text-[var(--fg-secondary)] hover:text-[var(--fg-primary)]"
            }`}
          >
            <HelpCircle className="w-3.5 h-3.5" />
          </button>

          {shortcutsOpen && (
            <div
              role="dialog"
              aria-label="Keyboard shortcuts"
              className="absolute right-0 top-[calc(100%+6px)] w-[248px] p-3 bg-[var(--bg-elevated)] border border-[var(--border-default)] shadow-[var(--shadow-popover)] rounded-[10px] z-50 wb-popover-enter"
            >
              <div className="text-[11px] font-semibold uppercase tracking-[0.05em] text-[var(--fg-muted)] mb-2">
                Keyboard Shortcuts
              </div>
              <div className="flex flex-col gap-1.5">
                {SHORTCUTS.map((item) => (
                  <div
                    key={item.label}
                    className="flex items-center justify-between gap-3 text-[12px]"
                  >
                    <span className="text-[var(--fg-secondary)]">
                      {item.label}
                    </span>
                    <span className="flex items-center gap-1 shrink-0">
                      {item.keys.map((key) => (
                        <kbd key={key} className="wb-kbd">
                          {key}
                        </kbd>
                      ))}
                    </span>
                  </div>
                ))}
              </div>
            </div>
          )}
        </div>
      </div>
    </header>
  );
}
