// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { useVisibleInterval } from "./useVisibleInterval";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

type Visibility = "visible" | "hidden";

function defineVisibility(state: Visibility) {
  Object.defineProperty(document, "visibilityState", {
    configurable: true,
    get: () => state,
  });
  Object.defineProperty(document, "hidden", {
    configurable: true,
    get: () => state === "hidden",
  });
}

function changeVisibility(state: Visibility) {
  act(() => {
    defineVisibility(state);
    document.dispatchEvent(new Event("visibilitychange"));
  });
}

const cleanups: Array<() => void> = [];

function mountInterval(callback: () => void, delayMs: number) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const render = (cb: () => void, delay: number) => {
    act(() => {
      root.render(<Probe callback={cb} delayMs={delay} />);
    });
  };
  render(callback, delayMs);
  let unmounted = false;
  const unmount = () => {
    if (unmounted) return;
    unmounted = true;
    act(() => root.unmount());
    container.remove();
  };
  cleanups.push(unmount);
  return {
    rerender: render,
    unmount,
  };
}

function Probe({
  callback,
  delayMs,
}: {
  callback: () => void;
  delayMs: number;
}) {
  useVisibleInterval(callback, delayMs);
  return null;
}

beforeEach(() => {
  vi.useFakeTimers();
  defineVisibility("visible");
});

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  vi.useRealTimers();
  defineVisibility("visible");
});

describe("useVisibleInterval", () => {
  it("ticks on the delay only while the document is visible", () => {
    const callback = vi.fn();
    mountInterval(callback, 1000);

    expect(callback).not.toHaveBeenCalled();
    vi.advanceTimersByTime(999);
    expect(callback).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(callback).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(2000);
    expect(callback).toHaveBeenCalledTimes(3);

    changeVisibility("hidden");
    vi.advanceTimersByTime(10_000);
    expect(callback).toHaveBeenCalledTimes(3);

    // Returning to visible refreshes once immediately and restarts the timer.
    changeVisibility("visible");
    expect(callback).toHaveBeenCalledTimes(4);
    vi.advanceTimersByTime(1000);
    expect(callback).toHaveBeenCalledTimes(5);
  });

  it("does not start a timer when mounted while hidden", () => {
    defineVisibility("hidden");
    const callback = vi.fn();
    mountInterval(callback, 500);

    vi.advanceTimersByTime(5000);
    expect(callback).not.toHaveBeenCalled();

    changeVisibility("visible");
    expect(callback).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(500);
    expect(callback).toHaveBeenCalledTimes(2);
  });

  it("always invokes the latest callback without resetting the timer", () => {
    const first = vi.fn();
    const second = vi.fn();
    const handle = mountInterval(first, 1000);

    vi.advanceTimersByTime(600);
    handle.rerender(second, 1000);
    vi.advanceTimersByTime(400);
    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(1000);
    expect(first).not.toHaveBeenCalled();
    expect(second).toHaveBeenCalledTimes(2);
  });

  it("restarts the timer when the delay changes", () => {
    const callback = vi.fn();
    const handle = mountInterval(callback, 1000);
    vi.advanceTimersByTime(1000);
    expect(callback).toHaveBeenCalledTimes(1);

    handle.rerender(callback, 400);
    expect(callback).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(399);
    expect(callback).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(1);
    expect(callback).toHaveBeenCalledTimes(2);
  });

  it("calls immediately on every visible event without stacking timers", () => {
    const callback = vi.fn();
    mountInterval(callback, 1000);

    changeVisibility("visible");
    changeVisibility("visible");
    expect(callback).toHaveBeenCalledTimes(2);
    vi.advanceTimersByTime(1000);
    expect(callback).toHaveBeenCalledTimes(3);
  });

  it("stops the timer and removes its listener on unmount", () => {
    const callback = vi.fn();
    const handle = mountInterval(callback, 1000);
    vi.advanceTimersByTime(1000);
    expect(callback).toHaveBeenCalledTimes(1);

    handle.unmount();
    vi.advanceTimersByTime(10_000);
    expect(callback).toHaveBeenCalledTimes(1);

    act(() => {
      defineVisibility("hidden");
      document.dispatchEvent(new Event("visibilitychange"));
      defineVisibility("visible");
      document.dispatchEvent(new Event("visibilitychange"));
    });
    expect(callback).toHaveBeenCalledTimes(1);
  });
});
