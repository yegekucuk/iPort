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
  formatTrayHeader,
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
  if (systemTheme) {
    root.style.setProperty("--gnome-accent-light", systemTheme.accentHex);
    root.style.setProperty("--gnome-accent-dark", systemTheme.accentDarkHex);
  }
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

  // Apply resolved theme and GNOME accents to documentElement before paint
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

  const headerText = formatTrayHeader(totalVisible);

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
        previewMode ? "max-w-[340px] shadow-xl" : "min-h-full"
      } bg-[var(--window-bg-color)] text-[var(--window-fg-color)] border border-[var(--border-color)] rounded-[10px] overflow-hidden flex flex-col`}
    >
      <div ref={measureRef} className="w-full py-1.5 flex flex-col">
        {/* Header */}
        <div className="px-3 py-1.5 flex items-center justify-between gap-2">
          <span className="text-[12px] font-medium text-[var(--muted-fg-color)] truncate">
            {headerText}
          </span>
        </div>

        {/* Inline transient feedback banner (warnings / errors only) */}
        {feedback && (
          <div
            role="alert"
            className={`mx-2 mb-1 px-2.5 py-1.5 rounded-[7px] text-[12px] leading-snug flex items-start gap-2 border ${
              feedback.kind === "warning"
                ? "bg-[var(--entry-bg-color)] border-[var(--border-color)] text-[var(--window-fg-color)]"
                : "bg-[var(--destructive-soft-bg)] border-[var(--border-color)] text-[var(--window-fg-color)]"
            }`}
          >
            {feedback.kind === "warning" ? (
              <AlertTriangle
                className="w-3.5 h-3.5 mt-0.5 shrink-0"
                style={{ color: "var(--warning-color)" }}
                aria-hidden="true"
              />
            ) : (
              <AlertCircle
                className="w-3.5 h-3.5 mt-0.5 shrink-0"
                style={{ color: "var(--destructive-bg-color)" }}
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
              className="adw-flat-btn -mr-1 -mt-0.5 w-5 h-5 shrink-0 flex items-center justify-center text-[var(--muted-fg-color)] hover:text-[var(--window-fg-color)] cursor-pointer"
            >
              <X className="w-3 h-3" />
            </button>
          </div>
        )}

        {/* Scrollable Port List */}
        {items.length > 0 && (
          <div
            ref={listRef}
            role="list"
            aria-label="Listening ports"
            className={`${
              feedback ? "max-h-[280px]" : "max-h-[360px]"
            } overflow-y-auto px-1.5 flex flex-col gap-0.5`}
          >
            {items.map((entry) => {
              const label = formatTrayRowLabel(entry);
              const isExpanded = expandedId === entry.id;
              const isFavorite = favorites.has(entry.favoriteKey);
              const pids = entryPids(entry);
              const pidDisplay = pids.join(", ");
              const isBusy = pids.some((pid) => busyPids.has(pid));
              const cwd = entry.cwd?.trim() ?? "";
              const isCopied = copiedEntryId === entry.id;

              return (
                <div key={entry.id} role="listitem" className="flex flex-col">
                  <button
                    type="button"
                    aria-expanded={isExpanded}
                    onClick={() =>
                      setExpandedId((prev) => (prev === entry.id ? null : entry.id))
                    }
                    title={label}
                    className={`w-full h-[30px] px-2.5 rounded-[6px] flex items-center justify-between gap-2 text-left text-[13px] transition-colors cursor-pointer ${
                      isExpanded
                        ? "bg-[var(--active-bg-color)] text-[var(--window-fg-color)] font-medium"
                        : "text-[var(--window-fg-color)] hover:bg-[var(--hover-bg-color)]"
                    }`}
                  >
                    <span className="truncate font-normal [font-variant-numeric:tabular-nums]">
                      {label}
                    </span>
                    {isExpanded ? (
                      <ChevronDown
                        className="w-3.5 h-3.5 shrink-0 text-[var(--muted-fg-color)]"
                        aria-hidden="true"
                      />
                    ) : (
                      <ChevronRight
                        className="w-3.5 h-3.5 shrink-0 text-[var(--muted-fg-color)]"
                        aria-hidden="true"
                      />
                    )}
                  </button>

                  {isExpanded && (
                    <div className="mt-0.5 mb-1 ml-2.5 pl-2 border-l border-[var(--hairline-color)] flex flex-col gap-0.5">
                      {entry.protocol === "tcp" && (
                        <button
                          type="button"
                          onClick={() => void handleOpenInBrowser(entry)}
                          className="w-full h-[28px] px-2 rounded-[6px] flex items-center gap-2 text-left text-[12.5px] text-[var(--window-fg-color)] hover:bg-[var(--hover-bg-color)] active:bg-[var(--active-bg-color)] transition-colors cursor-pointer"
                        >
                          <ExternalLink
                            className="w-3.5 h-3.5 shrink-0 text-[var(--muted-fg-color)]"
                            aria-hidden="true"
                          />
                          <span className="truncate">Open in Browser</span>
                        </button>
                      )}

                      <button
                        type="button"
                        onClick={() => void handleCopyUrl(entry)}
                        className="w-full h-[28px] px-2 rounded-[6px] flex items-center gap-2 text-left text-[12.5px] text-[var(--window-fg-color)] hover:bg-[var(--hover-bg-color)] active:bg-[var(--active-bg-color)] transition-colors cursor-pointer"
                      >
                        {isCopied ? (
                          <Check
                            className="w-3.5 h-3.5 shrink-0"
                            style={{ color: "var(--success-color)" }}
                            aria-hidden="true"
                          />
                        ) : (
                          <Copy
                            className="w-3.5 h-3.5 shrink-0 text-[var(--muted-fg-color)]"
                            aria-hidden="true"
                          />
                        )}
                        <span
                          className="truncate"
                          style={isCopied ? { color: "var(--success-color)" } : undefined}
                        >
                          {isCopied ? "Copied!" : "Copy URL"}
                        </span>
                      </button>

                      {cwd.length > 0 && (
                        <button
                          type="button"
                          onClick={() => void handleRevealFolder(cwd)}
                          className="w-full h-[28px] px-2 rounded-[6px] flex items-center gap-2 text-left text-[12.5px] text-[var(--window-fg-color)] hover:bg-[var(--hover-bg-color)] active:bg-[var(--active-bg-color)] transition-colors cursor-pointer"
                        >
                          <FolderOpen
                            className="w-3.5 h-3.5 shrink-0 text-[var(--muted-fg-color)]"
                            aria-hidden="true"
                          />
                          <span className="truncate">Reveal Folder</span>
                        </button>
                      )}

                      <button
                        type="button"
                        onClick={() => handleToggleFavorite(entry.favoriteKey)}
                        className="w-full h-[28px] px-2 rounded-[6px] flex items-center gap-2 text-left text-[12.5px] text-[var(--window-fg-color)] hover:bg-[var(--hover-bg-color)] active:bg-[var(--active-bg-color)] transition-colors cursor-pointer"
                      >
                        <Star
                          className={`w-3.5 h-3.5 shrink-0 ${
                            isFavorite
                              ? "fill-current text-amber-600 dark:text-amber-400"
                              : "text-[var(--muted-fg-color)]"
                          }`}
                          aria-hidden="true"
                        />
                        <span className="truncate">
                          {isFavorite ? "Remove from Favorites" : "Add to Favorites"}
                        </span>
                      </button>

                      {pids.length > 0 && (
                        <>
                          <div
                            role="separator"
                            className="my-1 mx-2 border-t border-[var(--hairline-color)]"
                          />

                          <button
                            type="button"
                            disabled={isBusy}
                            onClick={() => void handleSignalProcess(entry, "stop")}
                            className="w-full h-[28px] px-2 rounded-[6px] flex items-center gap-2 text-left text-[12.5px] text-[var(--window-fg-color)] hover:bg-[var(--hover-bg-color)] active:bg-[var(--active-bg-color)] disabled:opacity-50 disabled:cursor-not-allowed transition-colors cursor-pointer"
                          >
                            <Square
                              className="w-3.5 h-3.5 shrink-0 text-[var(--muted-fg-color)]"
                              aria-hidden="true"
                            />
                            <span className="truncate [font-variant-numeric:tabular-nums]">
                              Stop Process (PID {pidDisplay})
                            </span>
                          </button>

                          <button
                            type="button"
                            disabled={isBusy}
                            onClick={() => void handleSignalProcess(entry, "kill")}
                            className="w-full h-[28px] px-2 rounded-[6px] flex items-center gap-2 text-left text-[12.5px] text-[var(--destructive-bg-color)] hover:bg-[var(--destructive-soft-bg)] disabled:opacity-50 disabled:cursor-not-allowed transition-colors cursor-pointer"
                          >
                            <Zap
                              className="w-3.5 h-3.5 shrink-0"
                              aria-hidden="true"
                            />
                            <span className="truncate [font-variant-numeric:tabular-nums]">
                              Force Kill (PID {pidDisplay})
                            </span>
                          </button>
                        </>
                      )}
                    </div>
                  )}
                </div>
              );
            })}

            {totalVisible > MAX_TRAY_ENTRIES && (
              <button
                type="button"
                onClick={handleOpenMainWindow}
                className="w-full h-[30px] px-2.5 rounded-[6px] flex items-center text-left text-[12.5px] text-[var(--accent-bg-color)] hover:bg-[var(--hover-bg-color)] active:bg-[var(--active-bg-color)] transition-colors cursor-pointer"
              >
                <span className="truncate">
                  Show all {totalVisible} ports in iPort...
                </span>
              </button>
            )}
          </div>
        )}

        {/* Static Footer */}
        <div
          role="separator"
          className="my-1.5 mx-2.5 border-t border-[var(--hairline-color)]"
        />

        <div className="px-1.5 flex flex-col gap-0.5">
          <button
            type="button"
            onClick={handleOpenMainWindow}
            className="w-full h-[30px] px-2.5 rounded-[6px] flex items-center gap-2 text-left text-[13px] text-[var(--window-fg-color)] hover:bg-[var(--hover-bg-color)] active:bg-[var(--active-bg-color)] transition-colors cursor-pointer"
          >
            <AppWindow
              className="w-3.5 h-3.5 shrink-0 text-[var(--muted-fg-color)]"
              aria-hidden="true"
            />
            <span>Open iPort</span>
          </button>

          <button
            type="button"
            disabled={isRefreshing}
            onClick={handleRefresh}
            className="w-full h-[30px] px-2.5 rounded-[6px] flex items-center gap-2 text-left text-[13px] text-[var(--window-fg-color)] hover:bg-[var(--hover-bg-color)] active:bg-[var(--active-bg-color)] disabled:opacity-65 transition-colors cursor-pointer"
          >
            <RefreshCw
              className={`w-3.5 h-3.5 shrink-0 text-[var(--muted-fg-color)] ${
                isRefreshing ? "animate-spin" : ""
              }`}
              aria-hidden="true"
            />
            <span>{isRefreshing ? "Refreshing…" : "Refresh"}</span>
          </button>
        </div>

        <div
          role="separator"
          className="my-1.5 mx-2.5 border-t border-[var(--hairline-color)]"
        />

        <div className="px-1.5 flex flex-col">
          <button
            type="button"
            onClick={handleQuit}
            className="w-full h-[30px] px-2.5 rounded-[6px] flex items-center gap-2 text-left text-[13px] text-[var(--window-fg-color)] hover:bg-[var(--hover-bg-color)] active:bg-[var(--active-bg-color)] transition-colors cursor-pointer"
          >
            <LogOut
              className="w-3.5 h-3.5 shrink-0 text-[var(--muted-fg-color)]"
              aria-hidden="true"
            />
            <span>Quit iPort</span>
          </button>
        </div>
      </div>
    </div>
  );

  if (previewMode) {
    return (
      <div className="min-h-screen w-full flex items-start justify-center p-6 bg-[var(--view-bg-color)]">
        {popoverFrame}
      </div>
    );
  }

  return popoverFrame;
}
