import { describe, expect, it } from "vitest";
import {
  INITIAL_MPV_UI_STATE,
  mpvReducer,
  nextMpvShortcut,
  type MpvShortcutContext,
} from "./mpvPlayer";
import type {
  MpvExitInfo,
  MpvSessionState,
  MpvUiState,
  PlayerPrefs,
} from "./types";

const prefs: PlayerPrefs = {
  volume: 0.6,
  muted: false,
  speed: "1.25",
  loop: true,
};

function started(): MpvUiState {
  return mpvReducer(INITIAL_MPV_UI_STATE, {
    type: "start",
    sessionId: "s1",
    restoredFrom: 12,
    prefs,
    isAudio: false,
  });
}

function snapshot(
  overrides: Partial<MpvSessionState> = {},
): MpvSessionState {
  return {
    sessionId: "s1",
    source: { kind: "queue", id: 1 },
    isAudio: false,
    hasWindow: true,
    status: "playing",
    position: 30,
    duration: 120,
    volume: 50,
    muted: false,
    speed: 1.25,
    loop: true,
    fullscreen: false,
    buffering: false,
    error: null,
    ...overrides,
  };
}

function exit(overrides: Partial<MpvExitInfo> = {}): MpvExitInfo {
  return {
    sessionId: "s1",
    reason: "quit",
    position: 30,
    duration: 120,
    error: null,
    ...overrides,
  };
}

function playing(): MpvUiState {
  return mpvReducer(started(), { type: "snapshot", snapshot: snapshot() });
}

describe("mpvReducer start", () => {
  it("starts from idle with session prefs mapped and defaults reset", () => {
    const next = mpvReducer(INITIAL_MPV_UI_STATE, {
      type: "start",
      sessionId: "s1",
      restoredFrom: 12,
      prefs: { volume: 2, muted: true, speed: "1.25", loop: true },
      isAudio: true,
    });
    expect(next).toEqual({
      phase: "starting",
      sessionId: "s1",
      position: 0,
      duration: 0,
      buffering: false,
      volume: 1,
      muted: true,
      speed: "1.25",
      loop: true,
      fullscreen: false,
      hasWindow: false,
      isAudio: true,
      restoredFrom: 12,
      error: null,
      lastExit: null,
    });
  });

  it("can start again from error but not from an active or closed phase", () => {
    const active = playing();
    expect(
      mpvReducer(active, {
        type: "start",
        sessionId: "s2",
        restoredFrom: 0,
        prefs,
      }),
    ).toBe(active);

    const closed = mpvReducer(active, { type: "close" });
    expect(
      mpvReducer(closed, {
        type: "start",
        sessionId: "s2",
        restoredFrom: 0,
        prefs,
      }),
    ).toBe(closed);

    const errored = mpvReducer(active, {
      type: "failed",
      error: "player.mpv_failed: boom",
      sessionId: "s1",
    });
    const restarted = mpvReducer(errored, {
      type: "start",
      sessionId: "s2",
      restoredFrom: 0,
      prefs,
    });
    expect(restarted.phase).toBe("starting");
    expect(restarted.sessionId).toBe("s2");
    expect(restarted.error).toBeNull();
  });
});

describe("mpvReducer snapshot", () => {
  it("maps backend fields onto UI state and returns the same reference when unchanged", () => {
    const state = started();
    const next = mpvReducer(state, {
      type: "snapshot",
      snapshot: snapshot({
        status: "paused",
        position: 42,
        duration: 180,
        volume: 55,
        muted: true,
        speed: 1.1,
        loop: false,
        fullscreen: true,
        buffering: true,
        hasWindow: true,
        isAudio: true,
      }),
    });
    expect(next.phase).toBe("paused");
    expect(next.position).toBe(42);
    expect(next.duration).toBe(180);
    expect(next.volume).toBe(0.55);
    expect(next.muted).toBe(true);
    expect(next.speed).toBe("1.1");
    expect(next.loop).toBe(false);
    expect(next.fullscreen).toBe(true);
    expect(next.buffering).toBe(true);
    expect(next.isAudio).toBe(true);
    expect(next.error).toBeNull();
    expect(next.restoredFrom).toBe(12);

    expect(
      mpvReducer(next, {
        type: "snapshot",
        snapshot: snapshot({
          status: "paused",
          position: 42,
          duration: 180,
          volume: 55,
          muted: true,
          speed: 1.1,
          loop: false,
          fullscreen: true,
          buffering: true,
          hasWindow: true,
          isAudio: true,
        }),
      }),
    ).toBe(next);
  });

  it("ignores stale sessions, idle state and closed sessions", () => {
    expect(
      mpvReducer(INITIAL_MPV_UI_STATE, {
        type: "snapshot",
        snapshot: snapshot(),
      }),
    ).toBe(INITIAL_MPV_UI_STATE);

    const state = playing();
    expect(
      mpvReducer(state, {
        type: "snapshot",
        snapshot: snapshot({ sessionId: "other", position: 99 }),
      }),
    ).toBe(state);

    const closed = mpvReducer(state, { type: "close" });
    expect(
      mpvReducer(closed, {
        type: "snapshot",
        snapshot: snapshot({ position: 99 }),
      }),
    ).toBe(closed);
  });

  it("clears position and restoration on ended", () => {
    const state = playing();
    expect(state.restoredFrom).toBe(12);
    const ended = mpvReducer(state, {
      type: "snapshot",
      snapshot: snapshot({ status: "ended", position: 119, duration: 120 }),
    });
    expect(ended.phase).toBe("ended");
    expect(ended.position).toBe(0);
    expect(ended.restoredFrom).toBe(0);
    expect(ended.duration).toBe(120);
  });

  it("maps and preserves error strings for error snapshots", () => {
    const first = mpvReducer(playing(), {
      type: "snapshot",
      snapshot: snapshot({
        status: "error",
        error: "player.mpv_failed: decoder broke",
      }),
    });
    expect(first.phase).toBe("error");
    expect(first.error).toBe("player.mpv_failed: decoder broke");

    const second = mpvReducer(first, {
      type: "snapshot",
      snapshot: snapshot({ status: "error", error: null }),
    });
    expect(second.phase).toBe("error");
    expect(second.error).toBe("player.mpv_failed: decoder broke");

    const recoveredError = mpvReducer(first, {
      type: "snapshot",
      snapshot: snapshot({ status: "playing", position: 10, error: null }),
    });
    expect(recoveredError.phase).toBe("playing");
    expect(recoveredError.error).toBeNull();
  });
});

describe("mpvReducer optimistic and failed", () => {
  it("applies allowed optimistic fields while active", () => {
    const state = playing();
    const next = mpvReducer(state, {
      type: "optimistic",
      sessionId: "s1",
      patch: {
        phase: "paused",
        position: 44,
        volume: 3,
        muted: true,
        speed: "1.5",
        loop: false,
        fullscreen: true,
        buffering: true,
      },
    });
    expect(next.phase).toBe("paused");
    expect(next.position).toBe(44);
    expect(next.volume).toBe(1);
    expect(next.muted).toBe(true);
    expect(next.speed).toBe("1.5");
    expect(next.loop).toBe(false);
    expect(next.fullscreen).toBe(true);
    expect(next.buffering).toBe(true);

    expect(
      mpvReducer(state, {
        type: "optimistic",
        sessionId: "s1",
        patch: { volume: state.volume },
      }),
    ).toBe(state);
  });

  it("ignores optimistic updates from stale sessions, idle/error/closed phases", () => {
    const state = playing();
    expect(
      mpvReducer(state, {
        type: "optimistic",
        sessionId: "other",
        patch: { volume: 0.1 },
      }),
    ).toBe(state);
    expect(
      mpvReducer(INITIAL_MPV_UI_STATE, {
        type: "optimistic",
        patch: { volume: 0.1 },
      }),
    ).toBe(INITIAL_MPV_UI_STATE);

    const closed = mpvReducer(state, { type: "close" });
    expect(
      mpvReducer(closed, {
        type: "optimistic",
        patch: { volume: 0.1 },
      }),
    ).toBe(closed);

    const errored = mpvReducer(state, {
      type: "failed",
      error: "player.mpv_failed: boom",
      sessionId: "s1",
    });
    expect(
      mpvReducer(errored, {
        type: "optimistic",
        patch: { volume: 0.1 },
      }),
    ).toBe(errored);
  });

  it("moves active sessions to error on failed", () => {
    const state = playing();
    const failed = mpvReducer(state, {
      type: "failed",
      error: "player.mpv_unavailable: missing mpv",
      sessionId: "s1",
    });
    expect(failed.phase).toBe("error");
    expect(failed.error).toBe("player.mpv_unavailable: missing mpv");
    expect(failed.lastExit).toBe("error");
    expect(failed.buffering).toBe(false);

    expect(
      mpvReducer(state, {
        type: "failed",
        error: "stale",
        sessionId: "other",
      }),
    ).toBe(state);
    expect(
      mpvReducer(INITIAL_MPV_UI_STATE, { type: "failed", error: "x" }),
    ).toBe(INITIAL_MPV_UI_STATE);
  });
});

describe("mpvReducer exited, close and replay", () => {
  it("ignores stopped exits and stale or closed sessions", () => {
    const state = playing();
    expect(
      mpvReducer(state, { type: "exited", exit: exit({ reason: "stopped" }) }),
    ).toBe(state);
    expect(
      mpvReducer(state, {
        type: "exited",
        exit: exit({ sessionId: "other", reason: "quit" }),
      }),
    ).toBe(state);

    const closed = mpvReducer(state, { type: "close" });
    expect(
      mpvReducer(closed, { type: "exited", exit: exit({ reason: "quit" }) }),
    ).toBe(closed);
  });

  it("closes on quit", () => {
    const next = mpvReducer(playing(), {
      type: "exited",
      exit: exit({ reason: "quit" }),
    });
    expect(next.phase).toBe("closed");
    expect(next.lastExit).toBe("quit");
    expect(next.buffering).toBe(false);
  });

  it("ends with cleared position/restoredFrom on eof unless already errored", () => {
    const state = playing();
    const ended = mpvReducer(state, {
      type: "exited",
      exit: exit({ reason: "eof" }),
    });
    expect(ended.phase).toBe("ended");
    expect(ended.position).toBe(0);
    expect(ended.restoredFrom).toBe(0);
    expect(ended.lastExit).toBe("eof");

    const errored = mpvReducer(state, {
      type: "failed",
      error: "player.mpv_failed: boom",
      sessionId: "s1",
    });
    expect(
      mpvReducer(errored, { type: "exited", exit: exit({ reason: "eof" }) }),
    ).toBe(errored);
  });

  it("sets error unless already errored on error exit", () => {
    const state = playing();
    const failed = mpvReducer(state, {
      type: "exited",
      exit: exit({ reason: "error", error: "player.mpv_failed: detached" }),
    });
    expect(failed.phase).toBe("error");
    expect(failed.error).toBe("player.mpv_failed: detached");
    expect(failed.lastExit).toBe("error");

    const withoutDetail = mpvReducer(state, {
      type: "exited",
      exit: exit({ reason: "error", error: null }),
    });
    expect(withoutDetail.phase).toBe("error");
    expect(withoutDetail.error).toBeTruthy();

    expect(
      mpvReducer(failed, {
        type: "exited",
        exit: exit({ reason: "error", error: "again" }),
      }),
    ).toBe(failed);
  });

  it("closes idempotently and replays only from ended", () => {
    const state = playing();
    expect(
      mpvReducer(state, { type: "replay", sessionId: "s1" }),
    ).toBe(state);

    const ended = mpvReducer(state, {
      type: "exited",
      exit: exit({ reason: "eof" }),
    });
    expect(
      mpvReducer(ended, { type: "replay", sessionId: "other" }),
    ).toBe(ended);
    const replaying = mpvReducer(ended, { type: "replay", sessionId: "s1" });
    expect(replaying.phase).toBe("playing");
    expect(replaying.position).toBe(0);
    expect(replaying.restoredFrom).toBe(0);
    expect(replaying.error).toBeNull();
    expect(replaying.lastExit).toBeNull();

    const closed = mpvReducer(state, { type: "close" });
    expect(closed.phase).toBe("closed");
    expect(mpvReducer(closed, { type: "close" })).toBe(closed);
  });
});

const baseCtx: MpvShortcutContext = {
  phase: "playing",
  duration: 120,
  volume: 0.5,
  muted: false,
  isAudio: false,
  hasWindow: true,
  speed: "1",
};

describe("nextMpvShortcut guards", () => {
  it("closes on Escape even from editable targets", () => {
    expect(
      nextMpvShortcut(
        { key: "Escape", target: { tagName: "INPUT", type: "text" } },
        baseCtx,
      ),
    ).toEqual({ type: "close" });
    expect(nextMpvShortcut({ key: "Escape" }, { ...baseCtx, phase: "starting" })).toEqual({
      type: "close",
    });
  });

  it("ignores editable controls, non-range inputs and selects", () => {
    const editableTargets = [
      { tagName: "INPUT", type: "text" },
      { tagName: "INPUT", type: "search" },
      { tagName: "TEXTAREA" },
      { tagName: "SELECT" },
      { tagName: "DIV", isContentEditable: true },
    ];
    for (const target of editableTargets) {
      expect(nextMpvShortcut({ key: "k", target }, baseCtx)).toBeNull();
      expect(nextMpvShortcut({ key: "ArrowRight", target }, baseCtx)).toBeNull();
    }
  });

  it("lets a focused range keep its native arrows but still accepts other keys", () => {
    const range = { tagName: "INPUT", type: "range" };
    for (const key of ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"]) {
      expect(nextMpvShortcut({ key, target: range }, baseCtx)).toBeNull();
    }
    expect(nextMpvShortcut({ key: "k", target: range }, baseCtx)).toEqual({
      type: "togglePlay",
    });
  });

  it("keeps native Space/Enter activation on focused buttons", () => {
    const button = { tagName: "BUTTON" };
    expect(
      nextMpvShortcut({ key: " ", code: "Space", target: button }, baseCtx),
    ).toBeNull();
    expect(
      nextMpvShortcut({ key: "Enter", target: button }, baseCtx),
    ).toBeNull();
    expect(nextMpvShortcut({ key: "k", target: button }, baseCtx)).toEqual({
      type: "togglePlay",
    });
  });

  it("ignores ctrl, meta and alt modifiers", () => {
    for (const modifier of ["ctrlKey", "metaKey", "altKey"] as const) {
      expect(
        nextMpvShortcut({ key: "ArrowRight", [modifier]: true }, baseCtx),
      ).toBeNull();
      expect(nextMpvShortcut({ key: "k", [modifier]: true }, baseCtx)).toBeNull();
    }
  });

  it("ignores shortcuts outside active/ended phases", () => {
    for (const phase of ["idle", "starting", "error", "closed"] as const) {
      expect(nextMpvShortcut({ key: " " }, { ...baseCtx, phase })).toBeNull();
      expect(nextMpvShortcut({ key: "k" }, { ...baseCtx, phase })).toBeNull();
      expect(
        nextMpvShortcut({ key: "ArrowRight" }, { ...baseCtx, phase }),
      ).toBeNull();
      expect(nextMpvShortcut({ key: "f" }, { ...baseCtx, phase })).toBeNull();
    }
  });
});

describe("nextMpvShortcut keys", () => {
  it("toggles play with Space/K and replays when ended", () => {
    expect(nextMpvShortcut({ key: " ", code: "Space" }, baseCtx)).toEqual({
      type: "togglePlay",
    });
    expect(nextMpvShortcut({ key: "k" }, baseCtx)).toEqual({
      type: "togglePlay",
    });
    expect(nextMpvShortcut({ key: "K" }, baseCtx)).toEqual({
      type: "togglePlay",
    });

    const ended = { ...baseCtx, phase: "ended" as const };
    expect(nextMpvShortcut({ key: " ", code: "Space" }, ended)).toEqual({
      type: "replay",
    });
    expect(nextMpvShortcut({ key: "k" }, ended)).toEqual({ type: "replay" });
    expect(nextMpvShortcut({ key: "ArrowRight" }, ended)).toBeNull();
    expect(nextMpvShortcut({ key: "l" }, ended)).toBeNull();
  });

  it("seeks with arrows, Shift+arrows and J/L", () => {
    expect(nextMpvShortcut({ key: "ArrowRight" }, baseCtx)).toEqual({
      type: "seekBy",
      delta: 5,
    });
    expect(
      nextMpvShortcut({ key: "ArrowRight", shiftKey: true }, baseCtx),
    ).toEqual({ type: "seekBy", delta: 10 });
    expect(nextMpvShortcut({ key: "ArrowLeft" }, baseCtx)).toEqual({
      type: "seekBy",
      delta: -5,
    });
    expect(
      nextMpvShortcut({ key: "ArrowLeft", shiftKey: true }, baseCtx),
    ).toEqual({ type: "seekBy", delta: -10 });
    expect(nextMpvShortcut({ key: "j" }, baseCtx)).toEqual({
      type: "seekBy",
      delta: -10,
    });
    expect(nextMpvShortcut({ key: "l" }, baseCtx)).toEqual({
      type: "seekBy",
      delta: 10,
    });
  });

  it("adjusts volume and cycles speed", () => {
    expect(nextMpvShortcut({ key: "ArrowUp" }, baseCtx)).toEqual({
      type: "volumeBy",
      delta: 0.05,
    });
    expect(nextMpvShortcut({ key: "ArrowDown" }, baseCtx)).toEqual({
      type: "volumeBy",
      delta: -0.05,
    });
    expect(nextMpvShortcut({ key: "[" }, baseCtx)).toEqual({
      type: "cycleSpeed",
      direction: -1,
    });
    expect(nextMpvShortcut({ key: "]" }, baseCtx)).toEqual({
      type: "cycleSpeed",
      direction: 1,
    });
  });

  it("jumps with digits only when duration is known", () => {
    expect(nextMpvShortcut({ key: "5" }, baseCtx)).toEqual({
      type: "seekFraction",
      fraction: 0.5,
    });
    expect(nextMpvShortcut({ key: "0" }, baseCtx)).toEqual({
      type: "seekFraction",
      fraction: 0,
    });
    expect(
      nextMpvShortcut({ key: "5" }, { ...baseCtx, duration: 0 }),
    ).toBeNull();
  });

  it("toggles mute and gates fullscreen like the HTML5 modal", () => {
    expect(nextMpvShortcut({ key: "m" }, baseCtx)).toEqual({
      type: "toggleMute",
    });
    expect(nextMpvShortcut({ key: "M" }, baseCtx)).toEqual({
      type: "toggleMute",
    });
    expect(nextMpvShortcut({ key: "f" }, baseCtx)).toEqual({
      type: "toggleFullscreen",
    });
    expect(
      nextMpvShortcut({ key: "f" }, { ...baseCtx, isAudio: true }),
    ).toBeNull();
    expect(
      nextMpvShortcut({ key: "f" }, { ...baseCtx, hasWindow: false }),
    ).toBeNull();
    expect(
      nextMpvShortcut({ key: "f" }, { ...baseCtx, phase: "ended" }),
    ).toBeNull();
    expect(nextMpvShortcut({ key: "f" }, { ...baseCtx, phase: "paused" })).toEqual({
      type: "toggleFullscreen",
    });
    expect(nextMpvShortcut({ key: "q" }, baseCtx)).toBeNull();
  });
});
