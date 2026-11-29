import { useCallback, useEffect, useRef, useState } from "react";
import {
  fetchFavorites,
  fetchSystemTheme,
  subscribeFavoritesUpdated,
  toggleFavorite as toggleFavoriteRemote,
} from "../lib/tauri";
import type { FilterChip, SystemThemeInfo, ThemeMode } from "../types/port";

export interface ToastItem {
  id: number;
  kind: "info" | "success" | "warning" | "error";
  message: string;
}

const THEME_STORAGE_KEY = "iport:theme";

function loadInitialTheme(): ThemeMode {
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

export function usePortStore() {
  const [activeChip, setActiveChip] = useState<FilterChip>("all");
  const [searchQuery, setSearchQuery] = useState("");
  const [selectedId, setSelectedId] = useState<string | null>(null);
  const [theme, setThemeState] = useState<ThemeMode>(loadInitialTheme);
  const [systemTheme, setSystemTheme] = useState<SystemThemeInfo | null>(null);
  const [pendingKillId, setPendingKillId] = useState<string | null>(null);
  const [busyPids, setBusyPids] = useState<Set<number>>(new Set());
  const [favorites, setFavorites] = useState<Set<string>>(new Set());
  const [toasts, setToasts] = useState<ToastItem[]>([]);

  const toastCounter = useRef(0);
  const killResetTimer = useRef<number | null>(null);
  const busyPidsRef = useRef<Set<number>>(new Set());
  const isMountedRef = useRef(true);
  const pendingFavoriteToggles = useRef(0);
  const favoritesVersionRef = useRef(0);
  const favoriteQueue = useRef<Promise<void>>(Promise.resolve());

  useEffect(() => {
    let active = true;
    isMountedRef.current = true;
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
      isMountedRef.current = false;
      if (unlisten) {
        unlisten();
      }
    };
  }, []);

  useEffect(() => {
    let active = true;
    fetchSystemTheme()
      .then((info) => {
        if (!active) return;
        setSystemTheme(info);
        const root = document.documentElement;
        root.style.setProperty("--gnome-accent-light", info.accentHex);
        root.style.setProperty("--gnome-accent-dark", info.accentDarkHex);
      })
      .catch(() => {
        // Keep CSS fallback accents
      });
    return () => {
      active = false;
    };
  }, []);

  useEffect(() => {
    const root = document.documentElement;
    if (theme === "dark" || theme === "light") {
      root.dataset.theme = theme;
    } else if (systemTheme?.colorScheme === "prefer-dark" || systemTheme?.gtkTheme.toLowerCase().endsWith("-dark")) {
      root.dataset.theme = "dark";
    } else if (systemTheme?.colorScheme === "prefer-light") {
      root.dataset.theme = "light";
    } else {
      delete root.dataset.theme;
    }

    try {
      localStorage.setItem(THEME_STORAGE_KEY, theme);
    } catch {
      // Ignore storage errors
    }
  }, [theme, systemTheme]);

  const setTheme = useCallback((next: ThemeMode) => {
    setThemeState(next);
  }, []);

  const cycleTheme = useCallback(() => {
    setThemeState((prev) => {
      if (prev === "system") return "light";
      if (prev === "light") return "dark";
      return "system";
    });
  }, []);

  const pushToast = useCallback((kind: ToastItem["kind"], message: string) => {
    toastCounter.current += 1;
    const id = toastCounter.current;
    setToasts((prev) => [...prev.slice(-2), { id, kind, message }]);
    window.setTimeout(() => {
      setToasts((prev) => prev.filter((item) => item.id !== id));
    }, 3400);
  }, []);

  const dismissToast = useCallback((id: number) => {
    setToasts((prev) => prev.filter((item) => item.id !== id));
  }, []);

  const armPendingKill = useCallback((entryId: string | null) => {
    if (killResetTimer.current !== null) {
      window.clearTimeout(killResetTimer.current);
      killResetTimer.current = null;
    }
    setPendingKillId(entryId);
    if (entryId) {
      killResetTimer.current = window.setTimeout(() => {
        setPendingKillId(null);
        killResetTimer.current = null;
      }, 3200);
    }
  }, []);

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

  const toggleFavorite = useCallback((favoriteKey: string): Promise<boolean> => {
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

    const task = favoriteQueue.current.then(async (): Promise<boolean> => {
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
        return syncedSet.has(favoriteKey);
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
        throw new Error("Failed to update favorite.");
      }
    });

    favoriteQueue.current = task.then(
      () => undefined,
      () => undefined,
    );

    return task;
  }, []);

  return {
    activeChip,
    setActiveChip,
    searchQuery,
    setSearchQuery,
    selectedId,
    setSelectedId,
    theme,
    setTheme,
    cycleTheme,
    systemTheme,
    pendingKillId,
    armPendingKill,
    busyPids,
    markPidsBusy,
    hasBusyPid,
    favorites,
    toggleFavorite,
    toasts,
    pushToast,
    dismissToast,
  };
}
