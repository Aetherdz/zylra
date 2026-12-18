import { useEffect } from "react";

export interface ToastAction {
  label: string;
  onClick: () => void;
}

export interface ToastState {
  id: number;
  kind: "info" | "error" | "success";
  text: string;
  action?: ToastAction;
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
    const timer = window.setTimeout(
      onDone,
      toast.kind === "error" || toast.action ? 8000 : 4500,
    );
    return () => window.clearTimeout(timer);
  }, [toast, onDone]);

  return (
    <div className={`toast ${toast.kind}`} role="status">
      <span className="toast-dot" aria-hidden="true" />
      <span className="toast-text">{toast.text}</span>
      {toast.action && (
        <button
          type="button"
          className="toast-action"
          onClick={() => {
            toast.action?.onClick();
            onDone();
          }}
        >
          {toast.action.label}
        </button>
      )}
      <button type="button" className="toast-close" onClick={onDone} aria-label={closeLabel}>
        ×
      </button>
    </div>
  );
}
