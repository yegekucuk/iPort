import { useCallback, useEffect, useMemo, useRef } from "react";
import { StatusBar } from "./components/StatusBar";
import { ToastStack } from "./components/ToastStack";
import { TopBar } from "./components/TopBar";
import { PortInspector } from "./components/table/PortInspector";
import { PortTable } from "./components/table/PortTable";
import { useKeyboardNav } from "./hooks/useKeyboardNav";
import { usePortStream } from "./hooks/usePortStream";
import {
  copyToClipboard,
  killProcess,
  killProcesses,
  openInBrowser,
  revealInFolder,
  stopProcess,
  stopProcesses,
  subscribeTrayFeedback,
} from "./lib/tauri";
import { usePortStore } from "./store/usePortStore";
import type { ActionResult, PortEntry } from "./types/port";
import { filterEntries } from "./utils/filter";
import { buildPortUrl, entryPids } from "./utils/format";

export function App() {
  const {
    snapshot,
    isLoading,
    isRefreshing,
    error,
    previewMode,
    triggerRefresh,
  } = usePortStream();

  const {
    activeChip,
    setActiveChip,
    searchQuery,
    setSearchQuery,
    selectedId,
    setSelectedId,
    theme,
    cycleTheme,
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
  } = usePortStore();

  const searchInputRef = useRef<HTMLInputElement | null>(null);
  const orderedEntriesRef = useRef<PortEntry[]>([]);

  // Surface tray action errors / elevation warnings as in-app toasts when window is visible
  useEffect(() => {
    let active = true;
    let unlisten: (() => void) | null = null;

    subscribeTrayFeedback((payload) => {
      if (!active) return;
      pushToast(payload.kind, payload.message);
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
  }, [pushToast]);

  const visibleEntries = useMemo(
    () => filterEntries(snapshot.entries, activeChip, searchQuery),
    [snapshot.entries, activeChip, searchQuery],
  );

  const selectedEntry = useMemo(
    () => visibleEntries.find((e) => e.id === selectedId) ?? null,
    [visibleEntries, selectedId],
  );

  const handleActionResult = useCallback(
    (result: ActionResult, refreshAfter = false) => {
      if (result.ok) {
        pushToast("success", result.message);
        if (refreshAfter) {
          window.setTimeout(() => {
            void triggerRefresh();
          }, 250);
        }
      } else if (result.requiresElevation) {
        pushToast("warning", result.message);
      } else {
        pushToast("error", result.message);
      }
    },
    [pushToast, triggerRefresh],
  );

  const handleOpenBrowser = useCallback(
    async (entry: PortEntry) => {
      const res = await openInBrowser(entry.port, entry.bindAddress);
      handleActionResult(res);
    },
    [handleActionResult],
  );

  const handleCopyText = useCallback(
    async (text: string, label: string) => {
      const ok = await copyToClipboard(text);
      if (ok) {
        pushToast("success", `Copied ${label}: ${text}`);
      } else {
        pushToast("error", `Failed to copy ${label}`);
      }
    },
    [pushToast],
  );

  const handleCopyUrl = useCallback(
    (entry: PortEntry) => {
      const url = buildPortUrl(entry.port, entry.bindAddress);
      void handleCopyText(url, "URL");
    },
    [handleCopyText],
  );

  const handleRevealFolder = useCallback(
    async (path: string) => {
      const res = await revealInFolder(path);
      handleActionResult(res);
    },
    [handleActionResult],
  );

  const handleToggleFavorite = useCallback(
    async (entry: PortEntry) => {
      try {
        await toggleFavorite(entry.favoriteKey);
      } catch {
        pushToast("error", "Failed to save favorite.");
      }
    },
    [pushToast, toggleFavorite],
  );

  const handleStopProcess = useCallback(
    async (entry: PortEntry) => {
      const pids = entryPids(entry);
      if (pids.length === 0 || hasBusyPid(pids)) return;
      markPidsBusy(pids, true);
      try {
        const res =
          pids.length > 1
            ? await stopProcesses(pids)
            : await stopProcess(pids[0]);
        handleActionResult(res, true);
      } finally {
        markPidsBusy(pids, false);
      }
    },
    [handleActionResult, hasBusyPid, markPidsBusy],
  );

  const handleForceKillClick = useCallback(
    async (entry: PortEntry) => {
      const pids = entryPids(entry);
      if (pids.length === 0 || hasBusyPid(pids)) return;
      if (pendingKillId !== entry.id) {
        armPendingKill(entry.id);
        const pidLabel = pids.length > 1 ? `PIDs ${pids.join(", ")}` : `PID ${pids[0]}`;
        pushToast("warning", `Click Kill again to send SIGKILL to ${pidLabel}`);
        return;
      }

      armPendingKill(null);
      markPidsBusy(pids, true);
      try {
        const res =
          pids.length > 1
            ? await killProcesses(pids)
            : await killProcess(pids[0]);
        handleActionResult(res, true);
      } finally {
        markPidsBusy(pids, false);
      }
    },
    [armPendingKill, handleActionResult, hasBusyPid, markPidsBusy, pendingKillId, pushToast],
  );

  const handleClearFilters = useCallback(() => {
    setActiveChip("all");
    setSearchQuery("");
  }, [setActiveChip, setSearchQuery]);

  const handleClearSearch = useCallback(() => {
    setSearchQuery("");
  }, [setSearchQuery]);

  const handleRefresh = useCallback(() => {
    void triggerRefresh();
  }, [triggerRefresh]);

  const handleCloseInspector = useCallback(() => {
    setSelectedId(null);
  }, [setSelectedId]);

  const handleToggleSystem = useCallback(() => {
    setActiveChip((prev) => (prev === "system" ? "all" : "system"));
  }, [setActiveChip]);

  useKeyboardNav({
    entries: visibleEntries,
    orderedEntriesRef,
    selectedId,
    searchQuery,
    searchInputRef,
    onSelect: setSelectedId,
    onClearSearch: handleClearSearch,
    onToggleFavorite: handleToggleFavorite,
    onOpenBrowser: handleOpenBrowser,
    onCopyUrl: handleCopyUrl,
    onStopProcess: handleStopProcess,
    onRefresh: handleRefresh,
  });

  return (
    <div className="h-screen w-screen flex flex-col overflow-hidden bg-[var(--window-bg-color)] text-[var(--window-fg-color)]">
      <TopBar
        searchInputRef={searchInputRef}
        searchQuery={searchQuery}
        onSearchChange={setSearchQuery}
        activeChip={activeChip}
        onChipChange={setActiveChip}
        counts={snapshot.counts}
        theme={theme}
        onCycleTheme={cycleTheme}
        isRefreshing={isRefreshing}
        onRefresh={handleRefresh}
        previewMode={previewMode}
      />

      <div className="relative flex-1 min-h-0 flex flex-col">
        <PortTable
          entries={visibleEntries}
          orderedEntriesRef={orderedEntriesRef}
          isLoading={isLoading}
          selectedId={selectedId}
          activeChip={activeChip}
          searchQuery={searchQuery}
          onSelect={setSelectedId}
          onClearFilters={handleClearFilters}
          pendingKillId={pendingKillId}
          busyPids={busyPids}
          favorites={favorites}
          onToggleFavorite={handleToggleFavorite}
          onOpenBrowser={handleOpenBrowser}
          onCopyUrl={handleCopyUrl}
          onStopProcess={handleStopProcess}
          onForceKillClick={handleForceKillClick}
        />

        <ToastStack toasts={toasts} onDismiss={dismissToast} />
      </div>

      {selectedEntry && (
        <PortInspector
          entry={selectedEntry}
          isFavorite={favorites.has(selectedEntry.favoriteKey)}
          pendingKillId={pendingKillId}
          busyPids={busyPids}
          onClose={handleCloseInspector}
          onToggleFavorite={handleToggleFavorite}
          onCopyText={handleCopyText}
          onOpenBrowser={handleOpenBrowser}
          onRevealFolder={handleRevealFolder}
          onStopProcess={handleStopProcess}
          onForceKillClick={handleForceKillClick}
        />
      )}

      <StatusBar
        counts={snapshot.counts}
        activeChip={activeChip}
        timestampMs={snapshot.timestampMs}
        error={error}
        onToggleSystem={handleToggleSystem}
      />
    </div>
  );
}

export default App;
