import { useEffect, useRef } from "react";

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
  const rootRef = useRef<HTMLDivElement>(null);
  const onDoneRef = useRef(onDone);
  onDoneRef.current = onDone;

  useEffect(() => {
    const duration = toast.kind === "error" || toast.action ? 8000 : 4500;
    const root = rootRef.current;
    let remaining = duration;
    let started = 0;
    let timer: number | undefined;
    let paused = false;
    let hovered = false;
    let focused = false;

    const finish = () => {
      timer = undefined;
      onDoneRef.current();
    };
    const schedule = () => {
      started = Date.now();
      timer = window.setTimeout(finish, remaining);
    };
    const pause = () => {
      if (paused || timer === undefined) return;
      paused = true;
      window.clearTimeout(timer);
      timer = undefined;
      remaining = Math.max(0, remaining - (Date.now() - started));
    };
    const resume = () => {
      if (!paused) return;
      paused = false;
      schedule();
    };
    const sync = () => {
      if (hovered || focused) pause();
      else resume();
    };
    const onEnter = () => {
      hovered = true;
      sync();
    };
    const onLeave = () => {
      hovered = false;
      sync();
    };
    const onFocusIn = () => {
      focused = true;
      sync();
    };
    const onFocusOut = (event: FocusEvent) => {
      if (root?.contains(event.relatedTarget as Node | null)) return;
      focused = false;
      sync();
    };

    schedule();
    root?.addEventListener("mouseenter", onEnter);
    root?.addEventListener("mouseleave", onLeave);
    root?.addEventListener("focusin", onFocusIn);
    root?.addEventListener("focusout", onFocusOut);
    return () => {
      if (timer !== undefined) window.clearTimeout(timer);
      root?.removeEventListener("mouseenter", onEnter);
      root?.removeEventListener("mouseleave", onLeave);
      root?.removeEventListener("focusin", onFocusIn);
      root?.removeEventListener("focusout", onFocusOut);
    };
  }, [toast.id, toast.kind, Boolean(toast.action)]);

  return (
    <div
      ref={rootRef}
      className={`toast ${toast.kind}`}
      role={toast.kind === "error" ? "alert" : "status"}
      aria-atomic="true"
    >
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
