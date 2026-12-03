import { useLayoutEffect, useMemo, useState, type RefObject } from "react";
import {
  flexRender,
  getCoreRowModel,
  getSortedRowModel,
  useReactTable,
  type SortingState,
  type VisibilityState,
} from "@tanstack/react-table";
import { ArrowDown, ArrowUp, ArrowUpDown, Radio, Star } from "lucide-react";
import type { FilterChip, PortEntry } from "../../types/port";
import { partitionByFavorites } from "../../utils/filter";
import { buildPortColumns, type TableActionCallbacks } from "./columns";

interface PortTableProps extends Omit<TableActionCallbacks, "selectedId"> {
  entries: PortEntry[];
  orderedEntriesRef?: RefObject<PortEntry[]>;
  isLoading: boolean;
  selectedId: string | null;
  inspectorOpen: boolean;
  activeChip: FilterChip;
  searchQuery: string;
  onSelect: (id: string) => void;
  onClearFilters: () => void;
}

export function PortTable({
  entries,
  orderedEntriesRef,
  isLoading,
  selectedId,
  inspectorOpen,
  activeChip,
  searchQuery,
  onSelect,
  onClearFilters,
  pendingKillId,
  busyPids,
  favorites,
  onToggleFavorite,
  onOpenBrowser,
  onCopyUrl,
  onStopProcess,
  onForceKillClick,
}: PortTableProps) {
  const [sorting, setSorting] = useState<SortingState>([
    { id: "port", desc: false },
  ]);

  const hideCategory =
    inspectorOpen || (activeChip !== "all" && activeChip !== "favorites");

  const columnVisibility = useMemo<VisibilityState>(
    () => ({
      category: !hideCategory,
      bindAddress: !inspectorOpen,
      pid: !inspectorOpen,
      uptime: !inspectorOpen,
    }),
    [hideCategory, inspectorOpen],
  );

  const columns = useMemo(
    () =>
      buildPortColumns({
        selectedId,
        pendingKillId,
        busyPids,
        favorites,
        onToggleFavorite,
        onOpenBrowser,
        onCopyUrl,
        onStopProcess,
        onForceKillClick,
      }),
    [
      selectedId,
      pendingKillId,
      busyPids,
      favorites,
      onToggleFavorite,
      onOpenBrowser,
      onCopyUrl,
      onStopProcess,
      onForceKillClick,
    ],
  );

  const table = useReactTable({
    data: entries,
    columns,
    state: { sorting, columnVisibility },
    onSortingChange: setSorting,
    enableSortingRemoval: false,
    getCoreRowModel: getCoreRowModel(),
    getSortedRowModel: getSortedRowModel(),
    getRowId: (row) => row.id,
  });

  const sortedRows = table.getRowModel().rows;
  const rows = useMemo(
    () =>
      partitionByFavorites(sortedRows, (row) =>
        favorites.has(row.original.favoriteKey),
      ),
    [sortedRows, favorites],
  );

  useLayoutEffect(() => {
    if (orderedEntriesRef) {
      orderedEntriesRef.current = rows.map((row) => row.original);
    }
  }, [orderedEntriesRef, rows]);

  if (isLoading && entries.length === 0) {
    return (
      <div className="flex-1 bg-[var(--bg-canvas)] flex items-center justify-center text-[var(--fg-muted)] text-[13px]">
        Scanning local listening ports…
      </div>
    );
  }

  if (entries.length === 0) {
    const hasSearch = searchQuery.trim().length > 0;
    const isEmptyFavorites = activeChip === "favorites" && !hasSearch;
    const hasFilters = activeChip !== "all" || hasSearch;

    return (
      <div className="flex-1 bg-[var(--bg-canvas)] flex flex-col items-center justify-center gap-2.5 px-6 text-center">
        <div className="w-10 h-10 rounded-[10px] bg-[var(--bg-subtle)] border border-[var(--border-subtle)] flex items-center justify-center text-[var(--fg-muted)] mb-0.5">
          {isEmptyFavorites ? (
            <Star className="w-4 h-4" />
          ) : (
            <Radio className="w-4 h-4" />
          )}
        </div>
        <div className="text-[13.5px] font-medium text-[var(--fg-primary)]">
          {isEmptyFavorites
            ? "No favorite ports yet"
            : hasFilters
              ? "No ports match your filters"
              : "No active listeners detected"}
        </div>
        <p className="text-[12.5px] text-[var(--fg-muted)] max-w-sm">
          {isEmptyFavorites
            ? "Click the star on any port or press f to pin frequently used services here."
            : hasFilters
              ? "Clear your search query or switch back to All Ports to see every active listener."
              : "Start a local dev server, Docker container, or tunnel — iPort refreshes automatically."}
        </p>
        {hasFilters && (
          <button
            type="button"
            onClick={onClearFilters}
            className="wb-btn-subtle mt-1.5 h-7 px-3 text-[12px] font-medium text-[var(--fg-primary)] cursor-pointer"
          >
            {isEmptyFavorites ? "View All Ports" : "Clear filters"}
          </button>
        )}
      </div>
    );
  }

  return (
    <div className="flex-1 min-h-0 overflow-y-auto overflow-x-hidden bg-[var(--bg-canvas)]">
      <table className="w-full table-fixed border-collapse text-left">
        <thead className="sticky top-0 z-10 bg-[var(--bg-canvas)] border-b border-[var(--border-subtle)]">
          {table.getHeaderGroups().map((headerGroup) => (
            <tr key={headerGroup.id}>
              {headerGroup.headers.map((header) => {
                const canSort = header.column.getCanSort();
                const sorted = header.column.getIsSorted();
                const isNumeric =
                  header.id === "pid" || header.id === "uptime";
                const isActions = header.id === "actions";

                return (
                  <th
                    key={header.id}
                    scope="col"
                    style={{
                      width:
                        header.id === "process" ? undefined : header.getSize(),
                    }}
                    className={`h-[32px] px-3 text-[11px] font-medium uppercase tracking-[0.04em] text-[var(--fg-muted)] whitespace-nowrap ${
                      isNumeric || isActions ? "text-right" : "text-left"
                    }`}
                  >
                    {canSort ? (
                      <button
                        type="button"
                        onClick={header.column.getToggleSortingHandler()}
                        className={`inline-flex items-center gap-1 hover:text-[var(--fg-primary)] transition-colors cursor-pointer ${
                          isNumeric ? "flex-row-reverse" : ""
                        }`}
                      >
                        <span>
                          {flexRender(
                            header.column.columnDef.header,
                            header.getContext(),
                          )}
                        </span>
                        {sorted === "asc" ? (
                          <ArrowUp className="w-3 h-3 text-[var(--accent)]" />
                        ) : sorted === "desc" ? (
                          <ArrowDown className="w-3 h-3 text-[var(--accent)]" />
                        ) : (
                          <ArrowUpDown className="w-3 h-3 opacity-35" />
                        )}
                      </button>
                    ) : (
                      flexRender(
                        header.column.columnDef.header,
                        header.getContext(),
                      )
                    )}
                  </th>
                );
              })}
            </tr>
          ))}
        </thead>
        <tbody>
          {rows.map((row) => {
            const entry = row.original;
            const selected = entry.id === selectedId;
            return (
              <tr
                key={row.id}
                onClick={() => onSelect(entry.id)}
                aria-selected={selected}
                className={`group h-[46px] border-b border-[var(--border-subtle)] cursor-pointer transition-colors ${
                  selected
                    ? "bg-[var(--bg-selected)]"
                    : "hover:bg-[var(--bg-hover)]"
                }`}
              >
                {row.getVisibleCells().map((cell, idx) => {
                  const isNumeric =
                    cell.column.id === "pid" || cell.column.id === "uptime";
                  const isActions = cell.column.id === "actions";
                  const isProcess = cell.column.id === "process";
                  return (
                    <td
                      key={cell.id}
                      className={`px-3 py-1 align-middle ${
                        isProcess ? "overflow-hidden" : ""
                      } ${
                        idx === 0 && selected
                          ? "shadow-[inset_2px_0_0_var(--accent)]"
                          : ""
                      } ${isNumeric || isActions ? "text-right" : "text-left"}`}
                    >
                      {flexRender(
                        cell.column.columnDef.cell,
                        cell.getContext(),
                      )}
                    </td>
                  );
                })}
              </tr>
            );
          })}
        </tbody>
      </table>
    </div>
  );
}
