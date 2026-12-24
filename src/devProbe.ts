type DevProbeWindow = Window & {
  __zylraDevCounters?: Record<string, number>;
};

/**
 * Dev-only render/event counter mirrored to localStorage so the acceptance
 * harness can read it from the WebView profile without touching the app.
 * Release builds compile this out; nothing is written outside Vite's dev mode.
 */
export function bumpDevCounter(name: string, delta = 1): void {
  if (!import.meta.env.DEV || typeof window === "undefined") return;
  const scope = window as DevProbeWindow;
  const counters = (scope.__zylraDevCounters ??= {});
  const next = (counters[name] ?? 0) + delta;
  counters[name] = next;
  try {
    window.localStorage.setItem(`zylra.dev.${name}`, String(next));
  } catch {
    // Storage can be unavailable in private or restricted profiles.
  }
}
