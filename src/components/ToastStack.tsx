import { X } from "lucide-react";
import type { ToastItem } from "../store/usePortStore";

interface ToastStackProps {
  toasts: ToastItem[];
  onDismiss: (id: number) => void;
}

export function ToastStack({ toasts, onDismiss }: ToastStackProps) {
  if (toasts.length === 0) {
    return null;
  }

  const latest = toasts[toasts.length - 1];
  const dotColor =
    latest.kind === "success"
      ? "var(--success)"
      : latest.kind === "warning"
        ? "var(--warning)"
        : latest.kind === "error"
          ? "var(--destructive)"
          : "var(--accent)";

  return (
    <div
      role="status"
      aria-live="polite"
      className="absolute bottom-3.5 right-3.5 z-50 pointer-events-none"
    >
      <div className="pointer-events-auto flex items-center gap-2.5 pl-3 pr-1.5 py-2 rounded-[9px] bg-[var(--bg-elevated)] text-[var(--fg-primary)] shadow-[var(--shadow-popover)] border border-[var(--border-default)] text-[12.5px] wb-popover-enter">
        <span
          className="w-[7px] h-[7px] rounded-full shrink-0"
          style={{ backgroundColor: dotColor }}
          aria-hidden="true"
        />
        <span className="max-w-sm truncate">{latest.message}</span>
        <button
          type="button"
          onClick={() => onDismiss(latest.id)}
          aria-label="Dismiss notification"
          className="wb-btn w-6 h-6 flex items-center justify-center text-[var(--fg-muted)] hover:text-[var(--fg-primary)] cursor-pointer shrink-0"
        >
          <X className="w-3.5 h-3.5" />
        </button>
      </div>
    </div>
  );
}
