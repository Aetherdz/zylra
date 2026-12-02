import { useEffect } from "react";

export interface ToastState {
  id: number;
  kind: "info" | "error" | "success";
  text: string;
}

export function Toast({
  toast,
  onDone,
  closeLabel,
}: {
  toast: ToastState;
  onDone: () => void;
  closeLabel: string;
}) {
  useEffect(() => {
    const timer = window.setTimeout(onDone, toast.kind === "error" ? 8000 : 4500);
    return () => window.clearTimeout(timer);
  }, [toast, onDone]);

  return (
    <div className={`toast ${toast.kind}`} role="status">
      <span className="toast-dot" aria-hidden="true" />
      <span className="toast-text">{toast.text}</span>
      <button type="button" className="toast-close" onClick={onDone} aria-label={closeLabel}>
        ×
      </button>
    </div>
  );
}
