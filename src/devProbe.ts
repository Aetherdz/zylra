type DevProbeWindow = Window & {
  __zylraDevCounters?: Record<string, number>;
};

/**
 * Probe flag: always on under Vite dev and opt-in for a production build with
 * `VITE_ZYLRA_PROBE=1`, which the acceptance harness uses to measure release
 * frontend memory without React's development-only StrictMode double render.
 * Ordinary release builds leave it unset and compile the writes out.
 */
export const probeEnabled =
  import.meta.env.DEV || import.meta.env.VITE_ZYLRA_PROBE === "1";

/**
 * Dev-only render/event counter mirrored to localStorage so the acceptance
 * harness can read it from the WebView profile without touching the app.
 * Release builds compile this out unless the probe flag is set.
 */
export function bumpDevCounter(name: string, delta = 1): void {
  if (!probeEnabled || typeof window === "undefined") return;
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

/**
 * Dev-only snapshot of a virtualized list, mirrored to localStorage so the
 * acceptance harness can prove the lists stay windowed and that scrolling
 * reaches the end without reading the WebView DOM.
 */
export function probeListSnapshot(
  kind: "queue" | "history",
  list: HTMLElement | null,
  scroller: HTMLElement | null,
): void {
  if (!probeEnabled || typeof window === "undefined") return;
  try {
    const cards = list
      ? list.querySelectorAll<HTMLElement>(
          kind === "queue" ? ".download-card" : ".history-card",
        )
      : [];
    let first = -1;
    let last = -1;
    let images = 0;
    let imagesLoaded = 0;
    let maxDisplayed = 0;
    let maxNatural = 0;
    for (const card of cards) {
      const index = Number(card.dataset.index);
      if (Number.isNaN(index)) continue;
      if (first === -1 || index < first) first = index;
      if (index > last) last = index;
      for (const image of card.querySelectorAll<HTMLImageElement>("img")) {
        images += 1;
        const box = image.getBoundingClientRect();
        if (box.width > maxDisplayed) maxDisplayed = box.width;
        if (image.naturalWidth > maxNatural) maxNatural = image.naturalWidth;
        if (image.complete && image.naturalWidth > 0) imagesLoaded += 1;
      }
    }
    window.localStorage.setItem(`zylra.dev.cards.${kind}`, String(cards.length));
    window.localStorage.setItem(
      `zylra.dev.total.${kind}`,
      String(Number(list?.dataset.total ?? 0)),
    );
    window.localStorage.setItem(
      `zylra.dev.scroll.${kind}`,
      String(Math.round(scroller?.scrollTop ?? 0)),
    );
    window.localStorage.setItem(
      `zylra.dev.range.${kind}`,
      `${first}:${last}`,
    );
    window.localStorage.setItem(`zylra.dev.images.${kind}`, String(images));
    window.localStorage.setItem(
      `zylra.dev.imagesLoaded.${kind}`,
      String(imagesLoaded),
    );
    window.localStorage.setItem(
      `zylra.dev.imgDisplayed.${kind}`,
      String(Math.ceil(maxDisplayed)),
    );
    window.localStorage.setItem(
      `zylra.dev.imgNatural.${kind}`,
      String(maxNatural),
    );
  } catch {
    // Storage can be unavailable in private or restricted profiles.
  }
}

/**
 * Dev-only snapshot of the hidden state: the root class and how many CSS
 * animations are running or paused after the class toggle. Transitions are
 * counted separately because `animation-play-state` does not apply to them.
 * Lets the harness prove the background pause without reading the WebView DOM.
 */
export function probeHiddenClass(hidden: boolean): void {
  if (!probeEnabled || typeof window === "undefined") return;
  try {
    const animations = document.getAnimations();
    const keyframes = animations.filter(
      (entry): entry is CSSAnimation =>
        typeof CSSAnimation !== "undefined" && entry instanceof CSSAnimation,
    );
    const transitions = animations.filter(
      (entry): entry is CSSTransition =>
        typeof CSSTransition !== "undefined" && entry instanceof CSSTransition,
    );
    window.localStorage.setItem("zylra.dev.appHidden", hidden ? "1" : "0");
    window.localStorage.setItem(
      "zylra.dev.animTotal",
      String(keyframes.length),
    );
    window.localStorage.setItem(
      "zylra.dev.animRunning",
      String(keyframes.filter((entry) => entry.playState === "running").length),
    );
    window.localStorage.setItem(
      "zylra.dev.animPaused",
      String(keyframes.filter((entry) => entry.playState === "paused").length),
    );
    window.localStorage.setItem(
      "zylra.dev.transTotal",
      String(transitions.length),
    );
    window.localStorage.setItem(
      "zylra.dev.transRunning",
      String(
        transitions.filter((entry) => entry.playState === "running").length,
      ),
    );
  } catch {
    // Storage can be unavailable in private or restricted profiles.
  }
}
