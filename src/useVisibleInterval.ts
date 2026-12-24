import { useEffect, useRef } from "react";

/**
 * Runs `callback` on an interval only while the document is visible. The timer
 * is torn down when the window is hidden or unfocused and restarted (with one
 * immediate refresh call) when it returns, so hidden windows do no periodic
 * work.
 */
export function useVisibleInterval(callback: () => void, delayMs: number): void {
  const saved = useRef(callback);
  saved.current = callback;
  useEffect(() => {
    let timer: number | undefined;
    const stop = () => {
      if (timer !== undefined) {
        window.clearInterval(timer);
        timer = undefined;
      }
    };
    const start = () => {
      if (timer !== undefined) return;
      timer = window.setInterval(() => saved.current(), delayMs);
    };
    const onVisibility = () => {
      if (document.visibilityState === "visible") {
        saved.current();
        start();
      } else {
        stop();
      }
    };
    if (document.visibilityState === "visible") start();
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      stop();
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, [delayMs]);
}
