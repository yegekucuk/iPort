import {
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  AlertCircle,
  AlertTriangle,
  AppWindow,
  Check,
  ChevronDown,
  ChevronRight,
  Copy,
  ExternalLink,
  FolderOpen,
  LogOut,
  RefreshCw,
  Square,
  Star,
  X,
  Zap,
} from "lucide-react";
import appIcon from "../assets/icon.png";
import { usePortStream } from "../hooks/usePortStream";
import {
  copyTextNative,
  fetchFavorites,
  fetchSystemTheme,
  hideTrayPopover,
  isTauriRuntime,
  killProcess,
  killProcesses,
  openInBrowser,
  openMainWindow,
  quitApp,
  resizeTrayPopover,
  revealInFolder,
  stopProcess,
  stopProcesses,
  subscribeFavoritesUpdated,
  subscribePopoverShown,
  toggleFavorite as toggleFavoriteRemote,
} from "../lib/tauri";
import type { ActionResult, PortEntry, SystemThemeInfo, ThemeMode } from "../types/port";
import { buildPortUrl, entryPids } from "../utils/format";
import {
  formatTrayRowLabel,
  MAX_TRAY_ENTRIES,
  selectTrayEntries,
} from "../utils/tray";

const THEME_STORAGE_KEY = "iport:theme";
const PREVIEW_FAVORITES_STORAGE_KEY = "iport:preview-favorites";
const COPY_FEEDBACK_MS = 1500;
const BANNER_AUTO_CLEAR_MS = 4500;
const POST_SIGNAL_REFRESH_MS = 250;
const OUTER_BORDER_VERTICAL_PX = 2;

interface PopoverFeedback {
  kind: "warning" | "error";
  message: string;
}

function loadSavedTheme(): ThemeMode {
  try {
    const saved = localStorage.getItem(THEME_STORAGE_KEY);
    if (saved === "system" || saved === "dark" || saved === "light") {
      return saved;
    }
  } catch {
    // Ignore storage errors
  }
  return "system";
}

function applyThemeToDocument(theme: ThemeMode, systemTheme: SystemThemeInfo | null): void {
  const root = document.documentElement;
  if (theme === "dark" || theme === "light") {
    root.dataset.theme = theme;
  } else if (
    systemTheme?.colorScheme === "prefer-dark" ||
    systemTheme?.gtkTheme.toLowerCase().endsWith("-dark")
  ) {
    root.dataset.theme = "dark";
  } else if (systemTheme?.colorScheme === "prefer-light") {
    root.dataset.theme = "light";
  } else {
    delete root.dataset.theme;
  }
}

function getTrayRowText(entry: PortEntry): { primary: string; subtitle: string | null } {
  const trim = (value: string | null | undefined): string | null => {
    if (!value) return null;
    const trimmed = value.trim();
    return trimmed.length > 0 ? trimmed : null;
  };

  if (entry.docker) {
    const container = trim(entry.docker.containerName);
    return {
      primary: container ?? (trim(entry.processName) || "unknown"),
      subtitle: trim(entry.docker.composeProject) ?? "Docker",
    };
  }

  const framework = trim(entry.framework);
  if (framework) {
    const project = trim(entry.projectName);
    return {
      primary: framework,
      subtitle:
        project && project.toLowerCase() !== framework.toLowerCase()
          ? project
          : null,
    };
  }

  const processName = trim(entry.processName) || "unknown";
  if (entry.category === "docker") {
    return { primary: processName, subtitle: "Docker" };
  }
  const project = trim(entry.projectName);
  return {
    primary: processName,
    subtitle:
      project && project.toLowerCase() !== processName.toLowerCase()
        ? project
        : null,
  };
}

export function TrayPopover() {
  const { snapshot, isRefreshing, error: streamError, triggerRefresh } = usePortStream();
  const previewMode = !isTauriRuntime();

  const [theme, setTheme] = useState<ThemeMode>(loadSavedTheme);
  const [systemTheme, setSystemTheme] = useState<SystemThemeInfo | null>(null);
  const [favorites, setFavorites] = useState<Set<string>>(new Set());
  const [expandedId, setExpandedId] = useState<string | null>(null);
  const [copiedEntryId, setCopiedEntryId] = useState<string | null>(null);
  const [busyPids, setBusyPids] = useState<Set<number>>(new Set());
  const [feedback, setFeedback] = useState<PopoverFeedback | null>(null);

  const measureRef = useRef<HTMLDivElement | null>(null);
  const listRef = useRef<HTMLDivElement | null>(null);
  const lastSentHeightRef = useRef<number | null>(null);
  const resizeRafRef = useRef<number | null>(null);
  const isMountedRef = useRef(true);
  const busyPidsRef = useRef<Set<number>>(new Set());
  const pendingFavoriteToggles = useRef(0);
  const favoritesVersionRef = useRef(0);
  const favoriteQueue = useRef<Promise<void>>(Promise.resolve());
  const copyTimerRef = useRef<number | null>(null);
  const feedbackTimerRef = useRef<number | null>(null);
  const refreshTimersRef = useRef<Set<number>>(new Set());

  const clearFeedback = useCallback(() => {
    if (feedbackTimerRef.current !== null) {
      window.clearTimeout(feedbackTimerRef.current);
      feedbackTimerRef.current = null;
    }
    setFeedback(null);
  }, []);

  const showFeedback = useCallback((kind: PopoverFeedback["kind"], message: string) => {
    if (feedbackTimerRef.current !== null) {
      window.clearTimeout(feedbackTimerRef.current);
    }
    setFeedback({ kind, message });
    feedbackTimerRef.current = window.setTimeout(() => {
      if (isMountedRef.current) {
        setFeedback(null);
      }
      feedbackTimerRef.current = null;
    }, BANNER_AUTO_CLEAR_MS);
  }, []);

  const refreshThemeFromHost = useCallback(() => {
    setTheme(loadSavedTheme());
    fetchSystemTheme()
      .then((info) => {
        if (!isMountedRef.current) return;
        setSystemTheme(info);
      })
      .catch(() => {
        // Keep CSS fallback accents
      });
  }, []);

  const scheduleMeasureAndResize = useCallback((force = false) => {
    if (!isTauriRuntime()) return;
    if (resizeRafRef.current !== null) {
      window.cancelAnimationFrame(resizeRafRef.current);
    }
    resizeRafRef.current = window.requestAnimationFrame(() => {
      resizeRafRef.current = null;
      const el = measureRef.current;
      if (!el) return;
      const measured = Math.ceil(el.getBoundingClientRect().height) + OUTER_BORDER_VERTICAL_PX;
      if (measured <= 0) return;
      if (force || measured !== lastSentHeightRef.current) {
        lastSentHeightRef.current = measured;
        void resizeTrayPopover(measured).catch(() => {
          // Ignore transient window resize errors
        });
      }
    });
  }, []);

  // Track mount lifecycle and clean up timers on unmount
  useEffect(() => {
    isMountedRef.current = true;
    const refreshTimers = refreshTimersRef.current;
    return () => {
      isMountedRef.current = false;
      if (resizeRafRef.current !== null) {
        window.cancelAnimationFrame(resizeRafRef.current);
      }
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
      }
      if (feedbackTimerRef.current !== null) {
        window.clearTimeout(feedbackTimerRef.current);
      }
      for (const timer of refreshTimers) {
        window.clearTimeout(timer);
      }
      refreshTimers.clear();
    };
  }, []);

  // Fetch initial system theme & listen to cross-window localStorage theme updates
  useEffect(() => {
    refreshThemeFromHost();

    const handleStorage = (event: StorageEvent) => {
      if (event.key === THEME_STORAGE_KEY) {
        setTheme(loadSavedTheme());
      } else if (previewMode && event.key === PREVIEW_FAVORITES_STORAGE_KEY) {
        fetchFavorites()
          .then((keys) => {
            if (!isMountedRef.current || pendingFavoriteToggles.current > 0) return;
            favoritesVersionRef.current += 1;
            setFavorites(new Set(keys));
          })
          .catch(() => {});
      }
    };

    window.addEventListener("storage", handleStorage);
    return () => {
      window.removeEventListener("storage", handleStorage);
    };
  }, [previewMode, refreshThemeFromHost]);

  // Apply resolved light/dark theme to documentElement before paint
  useLayoutEffect(() => {
    applyThemeToDocument(theme, systemTheme);
  }, [theme, systemTheme]);

  // Surface port stream / refresh errors inside the inline banner
  useEffect(() => {
    if (streamError) {
      showFeedback("error", streamError);
    }
  }, [showFeedback, streamError]);

  // Fetch and subscribe to favorites updates
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;
    const initialVersion = favoritesVersionRef.current;

    fetchFavorites()
      .then((keys) => {
        if (
          !active ||
          pendingFavoriteToggles.current > 0 ||
          favoritesVersionRef.current !== initialVersion
        ) {
          return;
        }
        favoritesVersionRef.current += 1;
        setFavorites(new Set(keys));
      })
      .catch(() => {
        // Keep empty favorites on startup error
      });

    subscribeFavoritesUpdated((keys) => {
      if (!active || pendingFavoriteToggles.current > 0) return;
      favoritesVersionRef.current += 1;
      setFavorites(new Set(keys));
    }).then((fn) => {
      if (active) {
        unlisten = fn;
      } else {
        fn();
      }
    });

    return () => {
      active = false;
      if (unlisten) {
        unlisten();
      }
    };
  }, []);

  // Dismiss popover on Escape
  useEffect(() => {
    const handleKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        void hideTrayPopover().catch(() => {});
      }
    };
    window.addEventListener("keydown", handleKeyDown);
    return () => {
      window.removeEventListener("keydown", handleKeyDown);
    };
  }, []);

  // Reset transient UI state and re-measure when popover is shown
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;

    subscribePopoverShown(() => {
      if (!active) return;
      clearFeedback();
      if (copyTimerRef.current !== null) {
        window.clearTimeout(copyTimerRef.current);
        copyTimerRef.current = null;
      }
      setCopiedEntryId(null);
      setExpandedId(null);
      if (listRef.current) {
        listRef.current.scrollTop = 0;
      }
      refreshThemeFromHost();
      scheduleMeasureAndResize(true);
    }).then((fn) => {
      if (active) {
        unlisten = fn;
      } else {
        fn();
      }
    });

    return () => {
      active = false;
      if (unlisten) {
        unlisten();
      }
    };
  }, [clearFeedback, refreshThemeFromHost, scheduleMeasureAndResize]);

  // Keep Tauri window height tightly synced to content via ResizeObserver
  useEffect(() => {
    const el = measureRef.current;
    if (!el) return;

    scheduleMeasureAndResize(true);

    if (typeof ResizeObserver === "undefined") {
      return;
    }

    const observer = new ResizeObserver(() => {
      scheduleMeasureAndResize(false);
    });
    observer.observe(el);

    return () => {
      observer.disconnect();
    };
  }, [scheduleMeasureAndResize]);

  const { totalVisible, items } = useMemo(
    () => selectTrayEntries(snapshot.entries, favorites),
    [snapshot.entries, favorites],
  );

  const markPidsBusy = useCallback((pids: number[], busy: boolean) => {
    const next = new Set(busyPidsRef.current);
    for (const pid of pids) {
      if (busy) {
        next.add(pid);
      } else {
        next.delete(pid);
      }
    }
    busyPidsRef.current = next;
    setBusyPids(next);
  }, []);

  const hasBusyPid = useCallback((pids: number[]) => {
    return pids.some((pid) => busyPidsRef.current.has(pid));
  }, []);

  const scheduleDelayedRefresh = useCallback(() => {
    const timer = window.setTimeout(() => {
      refreshTimersRef.current.delete(timer);
      if (isMountedRef.current) {
        void triggerRefresh();
      }
    }, POST_SIGNAL_REFRESH_MS);
    refreshTimersRef.current.add(timer);
  }, [triggerRefresh]);

  const handleActionFailure = useCallback(
    (result: ActionResult) => {
      if (result.requiresElevation) {
        showFeedback("warning", result.message);
      } else {
        showFeedback("error", result.message);
      }
    },
    [showFeedback],
  );

  const handleToggleFavorite = useCallback(
    (favoriteKey: string) => {
      pendingFavoriteToggles.current += 1;
      favoritesVersionRef.current += 1;
      setFavorites((prev) => {
        const next = new Set(prev);
        if (next.has(favoriteKey)) {
          next.delete(favoriteKey);
        } else {
          next.add(favoriteKey);
        }
        return next;
      });

      const task = favoriteQueue.current.then(async () => {
        try {
          const synced = await toggleFavoriteRemote(favoriteKey);
          const syncedSet = new Set(synced);
          pendingFavoriteToggles.current = Math.max(
            0,
            pendingFavoriteToggles.current - 1,
          );
          if (isMountedRef.current && pendingFavoriteToggles.current === 0) {
            favoritesVersionRef.current += 1;
            setFavorites(syncedSet);
          }
        } catch {
          pendingFavoriteToggles.current = Math.max(
            0,
            pendingFavoriteToggles.current - 1,
          );
          if (isMountedRef.current && pendingFavoriteToggles.current === 0) {
            const resyncVersion = favoritesVersionRef.current;
            try {
              const latest = await fetchFavorites();
              if (
                isMountedRef.current &&
                pendingFavoriteToggles.current === 0 &&
                favoritesVersionRef.current === resyncVersion
              ) {
                favoritesVersionRef.current += 1;
                setFavorites(new Set(latest));
              }
            } catch {
              if (
                isMountedRef.current &&
                pendingFavoriteToggles.current === 0 &&
                favoritesVersionRef.current === resyncVersion
              ) {
                setFavorites((prev) => {
                  const reverted = new Set(prev);
                  if (reverted.has(favoriteKey)) {
                    reverted.delete(favoriteKey);
                  } else {
                    reverted.add(favoriteKey);
                  }
                  return reverted;
                });
              }
            }
          }
          if (isMountedRef.current) {
            showFeedback("error", "Failed to save favorite.");
          }
        }
      });

      favoriteQueue.current = task.then(
        () => undefined,
        () => undefined,
      );
    },
    [showFeedback],
  );

  const handleOpenInBrowser = useCallback(
    async (entry: PortEntry) => {
      try {
        const res = await openInBrowser(entry.port, entry.bindAddress);
        if (res.ok) {
          await hideTrayPopover();
        } else {
          handleActionFailure(res);
        }
      } catch (err) {
        showFeedback("error", err instanceof Error ? err.message : "Failed to open browser.");
      }
    },
    [handleActionFailure, showFeedback],
  );

  const handleCopyUrl = useCallback(
    async (entry: PortEntry) => {
      const url = buildPortUrl(entry.port, entry.bindAddress);
      try {
        const res = await copyTextNative(url);
        if (res.ok) {
          if (copyTimerRef.current !== null) {
            window.clearTimeout(copyTimerRef.current);
          }
          setCopiedEntryId(entry.id);
          copyTimerRef.current = window.setTimeout(() => {
            if (isMountedRef.current) {
              setCopiedEntryId((curr) => (curr === entry.id ? null : curr));
            }
            copyTimerRef.current = null;
          }, COPY_FEEDBACK_MS);
        } else {
          handleActionFailure(res);
        }
      } catch (err) {
        showFeedback("error", err instanceof Error ? err.message : "Failed to copy URL.");
      }
    },
    [handleActionFailure, showFeedback],
  );

  const handleRevealFolder = useCallback(
    async (path: string) => {
      try {
        const res = await revealInFolder(path);
        if (!res.ok) {
          handleActionFailure(res);
        }
      } catch (err) {
        showFeedback("error", err instanceof Error ? err.message : "Failed to reveal folder.");
      }
    },
    [handleActionFailure, showFeedback],
  );

  const handleSignalProcess = useCallback(
    async (entry: PortEntry, mode: "stop" | "kill") => {
      const pids = entryPids(entry);
      if (pids.length === 0 || hasBusyPid(pids)) {
        return;
      }
      markPidsBusy(pids, true);
      try {
        const res =
          mode === "stop"
            ? pids.length > 1
              ? await stopProcesses(pids)
              : await stopProcess(pids[0])
            : pids.length > 1
              ? await killProcesses(pids)
              : await killProcess(pids[0]);

        if (res.ok) {
          scheduleDelayedRefresh();
        } else {
          handleActionFailure(res);
        }
      } catch (err) {
        showFeedback(
          "error",
          err instanceof Error
            ? err.message
            : mode === "stop"
              ? "Failed to stop process."
              : "Failed to force kill process.",
        );
      } finally {
        markPidsBusy(pids, false);
      }
    },
    [handleActionFailure, hasBusyPid, markPidsBusy, scheduleDelayedRefresh, showFeedback],
  );

  const handleOpenMainWindow = useCallback(() => {
    void openMainWindow().catch((err) => {
      showFeedback("error", err instanceof Error ? err.message : "Failed to open iPort.");
    });
  }, [showFeedback]);

  const handleRefresh = useCallback(() => {
    void triggerRefresh();
  }, [triggerRefresh]);

  const handleQuit = useCallback(() => {
    void quitApp().catch((err) => {
      showFeedback("error", err instanceof Error ? err.message : "Failed to quit iPort.");
    });
  }, [showFeedback]);

  const popoverFrame = (
    <div
      className={`w-full ${
        previewMode
          ? "max-w-[360px] shadow-[var(--shadow-popover)]"
          : "min-h-full"
      } bg-[var(--bg-elevated)] text-[var(--fg-primary)] border border-[var(--border-default)] rounded-[12px] overflow-hidden flex flex-col`}
    >
      <div ref={measureRef} className="w-full flex flex-col">
        {/* Header */}
        <div className="px-3 py-2.5 border-b border-[var(--border-subtle)] flex items-center justify-between gap-2">
          <div className="flex items-center gap-2 min-w-0">
            <img
              src={appIcon}
              alt=""
              aria-hidden="true"
              draggable={false}
              className="w-[18px] h-[18px] rounded-[4px] object-contain shrink-0 select-none"
            />
            <span className="font-semibold text-[13px] tracking-[-0.015em] text-[var(--fg-primary)] shrink-0">
              <span className="text-[var(--accent)]">i</span>Port
            </span>
            <span className="inline-flex items-center gap-1.5 px-1.5 py-0.5 rounded-[5px] bg-[var(--bg-subtle)] text-[11px] font-medium text-[var(--fg-secondary)] font-mono-tabular shrink-0">
              <span
                className="w-1.5 h-1.5 rounded-full shrink-0"
                style={{
                  backgroundColor:
                    totalVisible > 0 ? "var(--success)" : "var(--fg-muted)",
                }}
                aria-hidden="true"
              />
              {totalVisible} active
            </span>
          </div>

          <button
            type="button"
            disabled={isRefreshing}
            onClick={handleRefresh}
            title={isRefreshing ? "Refreshing…" : "Refresh ports"}
            aria-label="Refresh ports"
            className="w-6 h-6 rounded-[6px] wb-btn shrink-0 flex items-center justify-center text-[var(--fg-secondary)] hover:text-[var(--fg-primary)] disabled:opacity-50 cursor-pointer"
          >
            <RefreshCw
              className={`w-3.5 h-3.5 ${isRefreshing ? "animate-spin" : ""}`}
              aria-hidden="true"
            />
          </button>
        </div>

        {/* Inline transient feedback banner (warnings / errors only) */}
        {feedback && (
          <div
            role="alert"
            className={`mx-2 mt-2 px-2.5 py-2 rounded-[8px] text-[12px] leading-snug flex items-start gap-2 border ${
              feedback.kind === "warning"
                ? "bg-[var(--warning-soft)] border-[var(--border-subtle)] text-[var(--fg-primary)]"
                : "bg-[var(--destructive-soft)] border-[var(--border-subtle)] text-[var(--fg-primary)]"
            }`}
          >
            {feedback.kind === "warning" ? (
              <AlertTriangle
                className="w-3.5 h-3.5 mt-0.5 shrink-0"
                style={{ color: "var(--warning)" }}
                aria-hidden="true"
              />
            ) : (
              <AlertCircle
                className="w-3.5 h-3.5 mt-0.5 shrink-0"
                style={{ color: "var(--destructive)" }}
                aria-hidden="true"
              />
            )}
            <span
              title={feedback.message}
              className="flex-1 min-w-0 break-words line-clamp-3"
            >
              {feedback.message}
            </span>
            <button
              type="button"
              onClick={clearFeedback}
              aria-label="Dismiss message"
              className="wb-btn -mr-1 -mt-0.5 w-5 h-5 shrink-0 flex items-center justify-center text-[var(--fg-muted)] hover:text-[var(--fg-primary)] cursor-pointer"
            >
              <X className="w-3 h-3" />
            </button>
          </div>
        )}

        {/* Scrollable Port List or Empty State */}
        {items.length > 0 ? (
          <div
            ref={listRef}
            role="list"
            aria-label="Listening ports"
            className={`${
              feedback ? "max-h-[280px]" : "max-h-[360px]"
            } overflow-y-auto p-1.5 flex flex-col gap-0.5`}
          >
            {items.map((entry) => {
              const { primary, subtitle } = getTrayRowText(entry);
              const fullLabel = formatTrayRowLabel(entry);
              const isExpanded = expandedId === entry.id;
              const isFavorite = favorites.has(entry.favoriteKey);
              const pids = entryPids(entry);
              const pidDisplay = pids.join(", ");
              const isBusy = pids.some((pid) => busyPids.has(pid));
              const cwd = entry.cwd?.trim() ?? "";
              const isCopied = copiedEntryId === entry.id;

              return (
                <div
                  key={entry.id}
                  role="listitem"
                  className={`group rounded-[8px] px-2.5 py-2 transition-colors ${
                    isExpanded
                      ? "bg-[var(--bg-subtle)]"
                      : "hover:bg-[var(--bg-hover)]"
                  }`}
                >
                  <div
                    onClick={() =>
                      setExpandedId((prev) => (prev === entry.id ? null : entry.id))
                    }
                    className="flex items-center justify-between gap-2 cursor-pointer"
                  >
                    <button
                      type="button"
                      aria-expanded={isExpanded}
                      title={fullLabel}
                      className="flex-1 min-w-0 flex items-center gap-2 text-left cursor-pointer focus-visible:rounded-[4px]"
                    >
                      <span
                        className="w-1.5 h-1.5 rounded-full shrink-0"
                        style={{
                          backgroundColor: entry.isCoreOs
                            ? "var(--fg-muted)"
                            : "var(--success)",
                        }}
                        aria-hidden="true"
                      />
                      <span className="font-mono-tabular text-[12.5px] font-semibold text-[var(--fg-primary)] shrink-0">
                        :{entry.port}
                      </span>
                      <div className="flex-1 min-w-0 flex items-baseline gap-1.5">
                        <span className="text-[12.5px] font-medium text-[var(--fg-primary)] truncate">
                          {primary}
                        </span>
                        {subtitle && (
                          <span className="text-[11px] text-[var(--fg-muted)] truncate">
                            {subtitle}
                          </span>
                        )}
                      </div>
                      {isFavorite && (
                        <Star
                          className="w-3 h-3 shrink-0 fill-current text-amber-500 dark:text-amber-400"
                          aria-label="Favorited"
                        />
                      )}
                    </button>

                    <div className="flex items-center gap-0.5 shrink-0">
                      <div
                        className={`flex items-center gap-0.5 transition-opacity ${
                          isCopied || isExpanded
                            ? "opacity-100"
                            : "opacity-0 group-hover:opacity-100 group-focus-within:opacity-100"
                        }`}
                      >
                        {entry.protocol === "tcp" && (
                          <button
                            type="button"
                            onClick={(e) => {
                              e.stopPropagation();
                              void handleOpenInBrowser(entry);
                            }}
                            title="Open in Browser"
                            aria-label={`Open port ${entry.port} in browser`}
                            className="w-6 h-6 rounded-[5px] wb-btn flex items-center justify-center text-[var(--fg-secondary)] hover:text-[var(--fg-primary)] cursor-pointer"
                          >
                            <ExternalLink className="w-3.5 h-3.5" aria-hidden="true" />
                          </button>
                        )}
                        <button
                          type="button"
                          onClick={(e) => {
                            e.stopPropagation();
                            void handleCopyUrl(entry);
                          }}
                          title={isCopied ? "Copied!" : "Copy URL"}
                          aria-label={
                            isCopied
                              ? "Copied URL"
                              : `Copy URL for port ${entry.port}`
                          }
                          className="w-6 h-6 rounded-[5px] wb-btn flex items-center justify-center text-[var(--fg-secondary)] hover:text-[var(--fg-primary)] cursor-pointer"
                        >
                          {isCopied ? (
                            <Check
                              className="w-3.5 h-3.5"
                              style={{ color: "var(--success)" }}
                              aria-hidden="true"
                            />
                          ) : (
                            <Copy className="w-3.5 h-3.5" aria-hidden="true" />
                          )}
                        </button>
                      </div>

                      <span
                        className="w-4 h-6 flex items-center justify-center text-[var(--fg-muted)]"
                        aria-hidden="true"
                      >
                        {isExpanded ? (
                          <ChevronDown className="w-3.5 h-3.5" />
                        ) : (
                          <ChevronRight className="w-3.5 h-3.5" />
                        )}
                      </span>
                    </div>
                  </div>

                  {isExpanded && (
                    <div className="mt-1.5 pt-1.5 border-t border-[var(--border-subtle)] flex items-center gap-1 flex-wrap">
                      {cwd.length > 0 && (
                        <button
                          type="button"
                          onClick={() => void handleRevealFolder(cwd)}
                          title={`Reveal folder (${cwd})`}
                          className="h-[24px] px-2 rounded-[5px] wb-btn inline-flex items-center gap-1 text-[11.5px] font-medium text-[var(--fg-secondary)] hover:text-[var(--fg-primary)] cursor-pointer"
                        >
                          <FolderOpen
                            className="w-3 h-3 shrink-0"
                            aria-hidden="true"
                          />
                          <span>Folder</span>
                        </button>
                      )}

                      <button
                        type="button"
                        onClick={() => handleToggleFavorite(entry.favoriteKey)}
                        title={
                          isFavorite ? "Remove from Favorites" : "Add to Favorites"
                        }
                        className="h-[24px] px-2 rounded-[5px] wb-btn inline-flex items-center gap-1 text-[11.5px] font-medium text-[var(--fg-secondary)] hover:text-[var(--fg-primary)] cursor-pointer"
                      >
                        <Star
                          className={`w-3 h-3 shrink-0 ${
                            isFavorite
                              ? "fill-current text-amber-500 dark:text-amber-400"
                              : ""
                          }`}
                          aria-hidden="true"
                        />
                        <span>{isFavorite ? "Unfav" : "Favorite"}</span>
                      </button>

                      {pids.length > 0 && (
                        <>
                          <button
                            type="button"
                            disabled={isBusy}
                            onClick={() => void handleSignalProcess(entry, "stop")}
                            title={`Stop process (SIGTERM · PID ${pidDisplay})`}
                            className="h-[24px] px-2 rounded-[5px] wb-btn inline-flex items-center gap-1 text-[11.5px] font-medium text-[var(--fg-secondary)] hover:text-[var(--fg-primary)] disabled:opacity-45 disabled:cursor-not-allowed cursor-pointer"
                          >
                            <Square
                              className="w-3 h-3 shrink-0"
                              aria-hidden="true"
                            />
                            <span>Stop</span>
                          </button>

                          <button
                            type="button"
                            disabled={isBusy}
                            onClick={() => void handleSignalProcess(entry, "kill")}
                            title={`Force kill process (SIGKILL · PID ${pidDisplay})`}
                            className="h-[24px] px-2 rounded-[5px] inline-flex items-center gap-1 text-[11.5px] font-medium text-[var(--destructive)] hover:bg-[var(--destructive-soft)] active:bg-[var(--destructive-soft)] disabled:opacity-45 disabled:cursor-not-allowed transition-colors cursor-pointer"
                          >
                            <Zap
                              className="w-3 h-3 shrink-0"
                              aria-hidden="true"
                            />
                            <span>Force Kill</span>
                          </button>
                        </>
                      )}
                    </div>
                  )}
                </div>
              );
            })}
          </div>
        ) : (
          <div className="px-4 py-7 flex flex-col items-center justify-center text-center">
            <span className="text-[12.5px] font-medium text-[var(--fg-secondary)]">
              No listening ports
            </span>
            <span className="mt-0.5 text-[11px] text-[var(--fg-muted)]">
              Active dev servers and services will appear here
            </span>
          </div>
        )}

        {/* Overflow indicator above footer */}
        {totalVisible > MAX_TRAY_ENTRIES && (
          <div className="px-2 pb-1.5">
            <button
              type="button"
              onClick={handleOpenMainWindow}
              className="w-full h-[26px] px-2.5 rounded-[6px] wb-btn flex items-center justify-center text-[11.5px] font-medium text-[var(--accent)] cursor-pointer"
            >
              <span className="truncate font-mono-tabular">
                +{totalVisible - MAX_TRAY_ENTRIES} more in iPort
              </span>
            </button>
          </div>
        )}

        {/* Footer */}
        <div className="px-2 py-2 border-t border-[var(--border-subtle)] bg-[var(--bg-sidebar)] flex items-center justify-between gap-1.5">
          <button
            type="button"
            onClick={handleOpenMainWindow}
            className="h-[28px] px-2.5 rounded-[6px] wb-btn-subtle flex items-center gap-1.5 text-[12px] font-medium text-[var(--fg-primary)] cursor-pointer"
          >
            <AppWindow
              className="w-3.5 h-3.5 shrink-0 text-[var(--fg-secondary)]"
              aria-hidden="true"
            />
            <span>Open iPort</span>
          </button>

          <button
            type="button"
            onClick={handleQuit}
            className="h-[28px] px-2.5 rounded-[6px] flex items-center gap-1.5 text-[12px] font-medium text-[var(--fg-muted)] hover:text-[var(--destructive)] hover:bg-[var(--destructive-soft)] transition-colors cursor-pointer"
          >
            <LogOut className="w-3.5 h-3.5 shrink-0" aria-hidden="true" />
            <span>Quit</span>
          </button>
        </div>
      </div>
    </div>
  );

  if (previewMode) {
    return (
      <div className="min-h-screen w-full flex items-start justify-center p-6 bg-[var(--bg-canvas)]">
        {popoverFrame}
      </div>
    );
  }

  return popoverFrame;
}
