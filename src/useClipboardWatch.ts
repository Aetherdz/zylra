import { useCallback, useEffect, useRef } from "react";
import { clipboardCandidate } from "./clipboard";
import { useVisibleInterval } from "./useVisibleInterval";

/**
 * Watches the clipboard while the app is open, independent of the active tab.
 * The first read after enabling records a baseline; later changes that are a
 * single http(s) URL call `onCandidate` (the caller shows the Add toast).
 * Access failures are reported once per watch session.
 */
export function useClipboardWatch({
  enabled,
  onCandidate,
  onUnavailable,
}: {
  enabled: boolean;
  onCandidate: (url: string) => void;
  onUnavailable: () => void;
}): void {
  const seen = useRef<string | null>(null);
  const blocked = useRef(false);
  const callbacks = useRef({ onCandidate, onUnavailable });
  callbacks.current = { onCandidate, onUnavailable };

  useEffect(() => {
    seen.current = null;
    blocked.current = false;
  }, [enabled]);

  const poll = useCallback(async () => {
    if (!enabled || blocked.current) return;
    if (
      typeof document !== "undefined" &&
      typeof document.hasFocus === "function" &&
      !document.hasFocus()
    ) {
      return;
    }
    try {
      if (!navigator.clipboard?.readText) throw new Error("unavailable");
      const text = await navigator.clipboard.readText();
      const candidate = clipboardCandidate(seen.current, text, enabled);
      seen.current = text;
      if (candidate) callbacks.current.onCandidate(candidate);
    } catch {
      if (blocked.current) return;
      blocked.current = true;
      callbacks.current.onUnavailable();
    }
  }, [enabled]);

  useVisibleInterval(() => {
    void poll();
  }, 1500);
}
