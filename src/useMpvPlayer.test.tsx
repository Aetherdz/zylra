// @vitest-environment happy-dom
import { StrictMode, act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import type { TFunction } from "./i18n";
import { loadPositions, savePrefs, savePositions } from "./playerStorage";
import type {
  MediaStreamInfo,
  MpvExitInfo,
  MpvSessionState,
  MpvStartRequest,
} from "./types";
import { useMpvPlayer, type MpvPlayerControls } from "./useMpvPlayer";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

const mockApi = vi.hoisted(() => ({
  mpvControl: vi.fn(),
  mpvStatus: vi.fn(),
  stopMpvPlayback: vi.fn(),
  startMpvPlayback: vi.fn(),
  listenMpvState: vi.fn(),
  listenMpvExit: vi.fn(),
}));

vi.mock("./api", () => ({
  api: {
    mpvControl: mockApi.mpvControl,
    mpvStatus: mockApi.mpvStatus,
    stopMpvPlayback: mockApi.stopMpvPlayback,
    startMpvPlayback: mockApi.startMpvPlayback,
  },
  listenMpvState: mockApi.listenMpvState,
  listenMpvExit: mockApi.listenMpvExit,
}));

const MEDIA_KEY = "/media/movie.mp4";

type StateHandler = (payload: MpvSessionState) => void;
type ExitHandler = (payload: MpvExitInfo) => void;

const cleanups: Array<() => void> = [];
let stateHandler: StateHandler | null = null;
let exitHandler: ExitHandler | null = null;
let starts: MpvStartRequest[] = [];
let registrationOrder: string[] = [];
let unlistenFns: Array<ReturnType<typeof vi.fn>> = [];
let startSnapshotFor: ((request: MpvStartRequest) => MpvSessionState) | null =
  null;
let startError: unknown = null;
let startDeferred:
  | { promise: Promise<MpvSessionState>; resolve: (s: MpvSessionState) => void }
  | null = null;

function makeMedia(overrides: Partial<MediaStreamInfo> = {}): MediaStreamInfo {
  return {
    url: "asset://movie.mp4",
    mime: "video/mp4",
    title: "Movie",
    isAudio: false,
    transcoded: false,
    filePath: MEDIA_KEY,
    thumbnail: "",
    subtitles: [],
    backend: "mpv",
    source: { kind: "queue", id: 7 },
    ...overrides,
  };
}

function snapshotFromRequest(
  request: MpvStartRequest,
  overrides: Partial<MpvSessionState> = {},
): MpvSessionState {
  return {
    sessionId: request.sessionId,
    source: request.source,
    isAudio: false,
    hasWindow: true,
    status: "playing",
    position: request.options.startSeconds,
    duration: 120,
    volume: request.options.volume,
    muted: request.options.muted,
    speed: request.options.speed,
    loop: request.options.loop,
    fullscreen: false,
    buffering: false,
    error: null,
    ...overrides,
  };
}

async function flush(rounds = 6): Promise<void> {
  for (let index = 0; index < rounds; index += 1) {
    await act(async () => {
      await Promise.resolve();
    });
  }
}

function mountHook(options: { media?: MediaStreamInfo; strict?: boolean } = {}) {
  const media = options.media ?? makeMedia();
  const notify = vi.fn();
  const onClose = vi.fn();
  const dict: Record<string, string> = {
    playerResumed: "Resumed from {time}",
    playerMpvFailed: "mpv could not play this file.",
    "error.player.mpv_failed": "mpv playback failed",
    "error.player.mpv_unavailable": "mpv missing",
  };
  const t = ((key: string, vars?: Record<string, string | number>) => {
    let text = dict[key] ?? key;
    if (vars) {
      for (const [name, value] of Object.entries(vars)) {
        text = text.replaceAll(`{${name}}`, String(value));
      }
    }
    return text;
  }) as unknown as TFunction;

  let controls: MpvPlayerControls | null = null;
  function Probe() {
    controls = useMpvPlayer({ media, t, notify, onClose });
    return null;
  }

  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  const tree = options.strict ? (
    <StrictMode>
      <Probe />
    </StrictMode>
  ) : (
    <Probe />
  );
  act(() => {
    root.render(tree);
  });

  let unmounted = false;
  const unmount = () => {
    if (unmounted) return;
    unmounted = true;
    act(() => root.unmount());
    container.remove();
  };
  cleanups.push(unmount);

  return {
    get controls(): MpvPlayerControls {
      if (!controls) throw new Error("hook has not rendered yet");
      return controls;
    },
    notify,
    onClose,
    media,
    unmount,
  };
}

function sessionIdOf(): string {
  expect(starts).toHaveLength(1);
  return starts[0].sessionId;
}

beforeEach(() => {
  vi.clearAllMocks();
  window.localStorage.clear();
  stateHandler = null;
  exitHandler = null;
  starts = [];
  registrationOrder = [];
  unlistenFns = [];
  startSnapshotFor = null;
  startError = null;
  startDeferred = null;

  mockApi.listenMpvState.mockImplementation(async (handler: StateHandler) => {
    registrationOrder.push("state");
    stateHandler = handler;
    const unlisten = vi.fn();
    unlistenFns.push(unlisten);
    return unlisten;
  });
  mockApi.listenMpvExit.mockImplementation(async (handler: ExitHandler) => {
    registrationOrder.push("exit");
    exitHandler = handler;
    const unlisten = vi.fn();
    unlistenFns.push(unlisten);
    return unlisten;
  });
  mockApi.startMpvPlayback.mockImplementation(async (request: MpvStartRequest) => {
    registrationOrder.push("start");
    starts.push(request);
    if (startDeferred) return startDeferred.promise;
    if (startError) throw startError;
    if (startSnapshotFor) return startSnapshotFor(request);
    return snapshotFromRequest(request);
  });
  mockApi.mpvControl.mockResolvedValue(undefined);
  mockApi.mpvStatus.mockResolvedValue({
    available: true,
    path: "/usr/bin/mpv",
    version: "0.37.0",
    session: null,
  });
  mockApi.stopMpvPlayback.mockResolvedValue(undefined);
});

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
});

describe("useMpvPlayer lifecycle", () => {
  it("registers listeners before starting and maps saved position/prefs into start options", async () => {
    savePositions({
      [MEDIA_KEY]: { t: 42, d: 120, at: 1000 },
    });
    savePrefs({ volume: 0.5, muted: true, speed: "1.25", loop: true });
    startSnapshotFor = (request) =>
      snapshotFromRequest(request, {
        position: 42,
        duration: 120,
        hasWindow: true,
        isAudio: false,
      });

    const hook = mountHook();
    await flush();

    expect(registrationOrder).toEqual(["state", "exit", "start"]);

    const request = starts[0];
    expect(request.sessionId).toMatch(/^[A-Za-z0-9_-]{8,64}$/);
    expect(request.source).toEqual({ kind: "queue", id: 7 });
    expect(request.options).toEqual({
      startSeconds: 42,
      volume: 50,
      muted: true,
      speed: 1.25,
      loop: true,
    });

    const controls = hook.controls;
    expect(controls.state.phase).toBe("playing");
    expect(controls.state.position).toBe(42);
    expect(controls.state.duration).toBe(120);
    expect(controls.state.volume).toBe(0.5);
    expect(controls.state.muted).toBe(true);
    expect(controls.state.speed).toBe("1.25");
    expect(controls.state.loop).toBe(true);
    expect(controls.state.hasWindow).toBe(true);
    expect(controls.state.restoredFrom).toBe(42);
    expect(controls.position).toBe(42);
    expect(controls.canSeek).toBe(true);
    expect(controls.canFullscreen).toBe(true);

    expect(hook.notify).toHaveBeenCalledTimes(1);
    expect(hook.notify).toHaveBeenCalledWith("info", "Resumed from 0:42");

    act(() => {
      stateHandler?.({
        ...snapshotFromRequest(request, { position: 50 }),
        status: "paused",
      });
    });
    expect(hook.notify).toHaveBeenCalledTimes(1);
    expect(hook.controls.state.phase).toBe("paused");
  });

  it("does not resume a position within five seconds of the end", async () => {
    savePositions({
      [MEDIA_KEY]: { t: 117, d: 120, at: 1000 },
    });
    mountHook();
    await flush();
    expect(starts).toHaveLength(1);
    expect(starts[0].options.startSeconds).toBe(0);
  });

  it("ignores stale session state and exit events", async () => {
    const hook = mountHook();
    await flush();
    const sessionId = sessionIdOf();

    act(() => {
      stateHandler?.({
        ...snapshotFromRequest(starts[0]),
        sessionId: "stale-session",
        status: "paused",
        position: 99,
      });
    });
    expect(hook.controls.state.phase).toBe("playing");
    expect(hook.controls.state.position).toBe(0);

    act(() => {
      exitHandler?.({
        sessionId: "stale-session",
        reason: "quit",
        position: 99,
        duration: 120,
        error: null,
      });
    });
    expect(hook.onClose).not.toHaveBeenCalled();
    expect(mockApi.stopMpvPlayback).not.toHaveBeenCalled();
    expect(hook.controls.state.phase).toBe("playing");
    expect(sessionId).toMatch(/^[A-Za-z0-9_-]+$/);
  });

  it("throttles playing position saves, persists pauses and clears on ended", async () => {
    startSnapshotFor = (request) =>
      snapshotFromRequest(request, {
        position: 20,
        duration: 100,
        volume: 100,
        hasWindow: true,
      });
    const hook = mountHook();
    await flush();
    const sessionId = sessionIdOf();
    const base = snapshotFromRequest(starts[0], {
      position: 20,
      duration: 100,
      volume: 100,
    });

    // The initial playing snapshot persists immediately (no prior save yet).
    expect(loadPositions()[MEDIA_KEY]?.t).toBe(20);

    act(() => {
      stateHandler?.({ ...base, position: 25 });
    });
    expect(loadPositions()[MEDIA_KEY]?.t).toBe(20);

    act(() => {
      stateHandler?.({ ...base, status: "paused", position: 30 });
    });
    expect(loadPositions()[MEDIA_KEY]?.t).toBe(30);
    expect(hook.controls.state.phase).toBe("paused");

    act(() => {
      stateHandler?.({ ...base, status: "paused", position: 31 });
    });
    expect(loadPositions()[MEDIA_KEY]?.t).toBe(30);

    act(() => {
      stateHandler?.({ ...base, status: "playing", position: 35 });
    });
    expect(loadPositions()[MEDIA_KEY]?.t).toBe(30);

    act(() => {
      stateHandler?.({
        ...base,
        sessionId,
        status: "ended",
        position: 100,
        duration: 100,
      });
    });
    expect(loadPositions()[MEDIA_KEY]).toBeUndefined();
    expect(hook.controls.state.phase).toBe("ended");
    expect(hook.controls.state.position).toBe(0);
    expect(hook.controls.state.restoredFrom).toBe(0);
    expect(loadPositions()[MEDIA_KEY]).toBeUndefined();
  });

  it("shows an error without spawning mpv when the media source is missing", async () => {
    const hook = mountHook({ media: makeMedia({ source: null }) });
    await flush();

    expect(starts).toHaveLength(0);
    expect(registrationOrder).toEqual([]);
    expect(hook.controls.state.phase).toBe("error");
    expect(hook.controls.state.error).toBe(
      "player.mpv_failed: missing media source",
    );
    expect(hook.notify).toHaveBeenCalledTimes(1);
    expect(hook.notify).toHaveBeenCalledWith("error", "mpv playback failed");

    act(() => hook.controls.close());
    expect(hook.onClose).toHaveBeenCalledTimes(1);
    expect(mockApi.stopMpvPlayback).not.toHaveBeenCalled();
  });

  it("fails state and notifies once when start_mpv_playback rejects", async () => {
    startError = new Error("player.mpv_unavailable: mpv not found");
    const hook = mountHook();
    await flush();

    expect(hook.controls.state.phase).toBe("error");
    expect(hook.controls.state.error).toBe(
      "player.mpv_unavailable: mpv not found",
    );
    expect(hook.controls.state.lastExit).toBe("error");
    expect(hook.notify).toHaveBeenCalledTimes(1);
    expect(hook.notify).toHaveBeenCalledWith("error", "mpv missing");

    act(() => {
      hook.controls.togglePlay();
      hook.controls.setVolume(0.2);
    });
    expect(mockApi.mpvControl).not.toHaveBeenCalled();

    act(() => hook.controls.close());
    expect(hook.onClose).toHaveBeenCalledTimes(1);
    expect(mockApi.stopMpvPlayback).not.toHaveBeenCalled();
  });

  it("does not double-start under StrictMode", async () => {
    const hook = mountHook({ strict: true });
    await flush();

    expect(starts).toHaveLength(1);
    expect(hook.controls.state.phase).toBe("playing");
    // First effect pass registered listeners, then unsubscribed on cleanup
    // before the second pass started mpv.
    expect(unlistenFns).toHaveLength(4);
    expect(unlistenFns[0]).toHaveBeenCalledTimes(1);
    expect(unlistenFns[1]).toHaveBeenCalledTimes(1);
    expect(unlistenFns[2]).not.toHaveBeenCalled();
    expect(unlistenFns[3]).not.toHaveBeenCalled();
  });

  it("retries stop when closed before start resolves", async () => {
    let resolveStart: ((state: MpvSessionState) => void) | null = null;
    const promise = new Promise<MpvSessionState>((resolve) => {
      resolveStart = resolve;
    });
    startDeferred = {
      promise,
      resolve: (state) => resolveStart?.(state),
    };
    const hook = mountHook();
    await flush();
    const sessionId = sessionIdOf();
    mockApi.stopMpvPlayback.mockClear();

    act(() => hook.controls.close());
    expect(mockApi.stopMpvPlayback).toHaveBeenCalledTimes(1);
    expect(mockApi.stopMpvPlayback).toHaveBeenCalledWith(sessionId);

    mockApi.stopMpvPlayback.mockClear();
    act(() => {
      resolveStart?.(
        snapshotFromRequest(starts[0], { position: 10, duration: 100 }),
      );
    });
    await flush();

    expect(mockApi.stopMpvPlayback).toHaveBeenCalledTimes(1);
    expect(mockApi.stopMpvPlayback).toHaveBeenCalledWith(sessionId);
  });
});

describe("useMpvPlayer controls", () => {
  function mountPlaying(overrides: Partial<MpvSessionState> = {}) {
    startSnapshotFor = (request) =>
      snapshotFromRequest(request, {
        position: 10,
        duration: 100,
        volume: 50,
        muted: false,
        speed: 1,
        loop: false,
        hasWindow: true,
        isAudio: false,
        ...overrides,
      });
    return mountHook();
  }

  it("sends transport, seek and preview actions with optimistic UI", async () => {
    const hook = mountPlaying();
    await flush();
    const sessionId = sessionIdOf();

    act(() => hook.controls.togglePlay());
    expect(mockApi.mpvControl).toHaveBeenLastCalledWith(sessionId, {
      type: "setPaused",
      paused: true,
    });
    expect(hook.controls.state.phase).toBe("paused");

    act(() => hook.controls.togglePlay());
    expect(mockApi.mpvControl).toHaveBeenLastCalledWith(sessionId, {
      type: "setPaused",
      paused: false,
    });
    expect(hook.controls.state.phase).toBe("playing");

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.seekBy(10));
    expect(mockApi.mpvControl).toHaveBeenCalledTimes(1);
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "seek",
      seconds: 20,
    });
    expect(hook.controls.state.position).toBe(20);
    expect(hook.controls.position).toBe(20);
    expect(loadPositions()[MEDIA_KEY]?.t).toBe(20);

    act(() => hook.controls.previewSeek(55));
    expect(hook.controls.position).toBe(55);
    expect(hook.controls.state.position).toBe(20);

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.commitSeek(55));
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "seek",
      seconds: 55,
    });
    expect(hook.controls.position).toBe(55);
    expect(hook.controls.state.position).toBe(55);
    expect(loadPositions()[MEDIA_KEY]?.t).toBe(55);

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.commitSeek(150));
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "seek",
      seconds: 100,
    });

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.seekBy(-500));
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "seek",
      seconds: 0,
    });

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.replay());
    expect(mockApi.mpvControl).not.toHaveBeenCalled();
  });

  it("sends volume/mute/speed/loop/fullscreen actions and persists preset prefs", async () => {
    const hook = mountPlaying();
    await flush();
    const sessionId = sessionIdOf();

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.setVolume(0.25));
    expect(mockApi.mpvControl.mock.calls).toEqual([
      [sessionId, { type: "setVolume", volume: 25 }],
      [sessionId, { type: "setMuted", muted: false }],
    ]);
    expect(hook.controls.state.volume).toBe(0.25);
    expect(hook.controls.state.muted).toBe(false);
    expect(loadPositions()).toBeDefined();

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.setVolume(0));
    expect(mockApi.mpvControl.mock.calls).toEqual([
      [sessionId, { type: "setVolume", volume: 0 }],
      [sessionId, { type: "setMuted", muted: true }],
    ]);
    expect(hook.controls.state.volume).toBe(0);
    expect(hook.controls.state.muted).toBe(true);

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.toggleMute());
    expect(mockApi.mpvControl.mock.calls).toEqual([
      [sessionId, { type: "setVolume", volume: 60 }],
      [sessionId, { type: "setMuted", muted: false }],
    ]);
    expect(hook.controls.state.volume).toBe(0.6);
    expect(hook.controls.state.muted).toBe(false);

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.toggleMute());
    expect(mockApi.mpvControl.mock.calls).toEqual([
      [sessionId, { type: "setVolume", volume: 60 }],
      [sessionId, { type: "setMuted", muted: true }],
    ]);
    expect(hook.controls.state.muted).toBe(true);

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.setSpeed("1.5"));
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setSpeed",
      speed: 1.5,
    });
    expect(hook.controls.state.speed).toBe("1.5");

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.setSpeed("1.1"));
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setSpeed",
      speed: 1.1,
    });
    expect(hook.controls.state.speed).toBe("1.1");

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.cycleSpeed(1));
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setSpeed",
      speed: 1.25,
    });
    expect(hook.controls.state.speed).toBe("1.25");

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.setSpeed("9"));
    expect(mockApi.mpvControl).not.toHaveBeenCalled();
    expect(hook.controls.state.speed).toBe("1.25");

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.toggleLoop());
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setLoop",
      loop: true,
    });
    expect(hook.controls.state.loop).toBe(true);

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.toggleFullscreen());
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setFullscreen",
      fullscreen: true,
    });
    expect(hook.controls.state.fullscreen).toBe(true);

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.toggleFullscreen());
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setFullscreen",
      fullscreen: false,
    });

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.showWindow());
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "showWindow",
    });
  });

  it("gates fullscreen for audio/no-window sessions", async () => {
    const hook = mountPlaying({ isAudio: true, hasWindow: false });
    await flush();
    expect(hook.controls.canFullscreen).toBe(false);
    act(() => hook.controls.toggleFullscreen());
    expect(mockApi.mpvControl).not.toHaveBeenCalled();
  });

  it("reconciles with mpv_status when a control invoke rejects", async () => {
    const hook = mountPlaying();
    await flush();
    const sessionId = sessionIdOf();

    mockApi.mpvControl.mockRejectedValueOnce(new Error("ipc dropped"));
    mockApi.mpvStatus.mockResolvedValueOnce({
      available: true,
      path: "/usr/bin/mpv",
      version: null,
      session: snapshotFromRequest(starts[0], {
        status: "paused",
        position: 12,
        duration: 100,
        volume: 50,
        muted: false,
        speed: 1,
        loop: false,
        fullscreen: false,
      }),
    });

    act(() => hook.controls.setVolume(0.2));
    expect(hook.controls.state.volume).toBe(0.2);
    await flush();

    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setVolume",
      volume: 20,
    });
    expect(mockApi.mpvStatus).toHaveBeenCalledTimes(1);
    expect(hook.controls.state.volume).toBe(0.5);
    expect(hook.controls.state.muted).toBe(false);
    expect(hook.controls.state.phase).toBe("paused");
  });

  it("stops the session on close, persists position and calls onClose once", async () => {
    startSnapshotFor = (request) =>
      snapshotFromRequest(request, {
        position: 25,
        duration: 100,
        volume: 100,
      });
    const hook = mountHook();
    await flush();
    const sessionId = sessionIdOf();

    act(() => {
      hook.controls.close();
      hook.controls.close();
    });

    expect(mockApi.stopMpvPlayback).toHaveBeenCalledTimes(1);
    expect(mockApi.stopMpvPlayback).toHaveBeenCalledWith(sessionId);
    expect(hook.onClose).toHaveBeenCalledTimes(1);
    expect(hook.controls.state.phase).toBe("closed");
    expect(loadPositions()[MEDIA_KEY]?.t).toBe(25);

    hook.unmount();
    expect(mockApi.stopMpvPlayback).toHaveBeenCalledTimes(1);
    expect(hook.onClose).toHaveBeenCalledTimes(1);
  });

  it("replays from ended and stops only after playback resumes", async () => {
    startSnapshotFor = (request) =>
      snapshotFromRequest(request, {
        position: 30,
        duration: 100,
        volume: 100,
      });
    const hook = mountHook();
    await flush();
    const sessionId = sessionIdOf();

    act(() => {
      exitHandler?.({
        sessionId,
        reason: "eof",
        position: 30,
        duration: 100,
        error: null,
      });
    });
    expect(hook.controls.state.phase).toBe("ended");
    expect(hook.controls.state.position).toBe(0);
    expect(hook.controls.state.restoredFrom).toBe(0);
    expect(loadPositions()[MEDIA_KEY]).toBeUndefined();
    expect(hook.onClose).not.toHaveBeenCalled();
    expect(mockApi.stopMpvPlayback).not.toHaveBeenCalled();

    mockApi.mpvControl.mockClear();
    act(() => hook.controls.replay());
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "replay",
    });
    expect(hook.controls.state.phase).toBe("playing");

    act(() => hook.controls.close());
    expect(mockApi.stopMpvPlayback).toHaveBeenCalledWith(sessionId);
    expect(hook.onClose).toHaveBeenCalledTimes(1);
  });

  it("treats ended state as non-seekable until replay", async () => {
    const hook = mountPlaying();
    await flush();
    const sessionId = sessionIdOf();

    act(() => {
      stateHandler?.({
        ...snapshotFromRequest(starts[0]),
        sessionId,
        status: "ended",
        position: 100,
        duration: 100,
      });
    });
    expect(hook.controls.canSeek).toBe(false);
    mockApi.mpvControl.mockClear();
    act(() => hook.controls.seekBy(10));
    act(() => hook.controls.previewSeek(20));
    expect(mockApi.mpvControl).not.toHaveBeenCalled();
    expect(hook.controls.position).toBe(0);
  });
});

describe("useMpvPlayer exits", () => {
  it("persists on quit exit, closes the modal and does not send stop", async () => {
    startSnapshotFor = (request) =>
      snapshotFromRequest(request, {
        position: 40,
        duration: 100,
        volume: 100,
      });
    const hook = mountHook();
    await flush();
    const sessionId = sessionIdOf();

    act(() => {
      exitHandler?.({
        sessionId,
        reason: "quit",
        position: 45,
        duration: 100,
        error: null,
      });
    });

    expect(loadPositions()[MEDIA_KEY]?.t).toBe(45);
    expect(hook.controls.state.phase).toBe("closed");
    expect(hook.controls.state.lastExit).toBe("quit");
    expect(hook.onClose).toHaveBeenCalledTimes(1);
    expect(mockApi.stopMpvPlayback).not.toHaveBeenCalled();

    hook.unmount();
    expect(mockApi.stopMpvPlayback).not.toHaveBeenCalled();
    expect(hook.onClose).toHaveBeenCalledTimes(1);
  });

  it("clears the stored position on a quit close to the end", async () => {
    startSnapshotFor = (request) =>
      snapshotFromRequest(request, {
        position: 30,
        duration: 100,
        volume: 100,
      });
    const hook = mountHook();
    await flush();
    const sessionId = sessionIdOf();
    expect(loadPositions()[MEDIA_KEY]?.t).toBe(30);

    act(() => {
      exitHandler?.({
        sessionId,
        reason: "quit",
        position: 99,
        duration: 100,
        error: null,
      });
    });

    expect(loadPositions()[MEDIA_KEY]).toBeUndefined();
    expect(hook.onClose).toHaveBeenCalledTimes(1);
  });

  it("sets error state and notifies once on error exit", async () => {
    const hook = mountPlayingForErrors();
    await flush();
    const sessionId = sessionIdOf();

    act(() => {
      exitHandler?.({
        sessionId,
        reason: "error",
        position: 12,
        duration: 100,
        error: "player.mpv_failed: decoder broke",
      });
    });

    expect(hook.controls.state.phase).toBe("error");
    expect(hook.controls.state.error).toBe(
      "player.mpv_failed: decoder broke",
    );
    expect(hook.controls.state.lastExit).toBe("error");
    expect(hook.notify).toHaveBeenCalledTimes(1);
    expect(hook.notify).toHaveBeenCalledWith("error", "mpv playback failed");

    // Duplicate or follow-up exit events are ignored.
    act(() => {
      exitHandler?.({
        sessionId,
        reason: "error",
        position: 12,
        duration: 100,
        error: "player.mpv_failed: again",
      });
    });
    expect(hook.notify).toHaveBeenCalledTimes(1);

    mockApi.mpvControl.mockClear();
    act(() => {
      hook.controls.togglePlay();
      hook.controls.seekBy(5);
      hook.controls.setVolume(0.2);
      hook.controls.toggleMute();
      hook.controls.setSpeed("1.5");
      hook.controls.cycleSpeed(1);
      hook.controls.toggleLoop();
      hook.controls.toggleFullscreen();
      hook.controls.replay();
    });
    expect(mockApi.mpvControl).not.toHaveBeenCalled();

    act(() => hook.controls.close());
    expect(hook.onClose).toHaveBeenCalledTimes(1);
    expect(mockApi.stopMpvPlayback).not.toHaveBeenCalled();
  });

  it("notifies once when a snapshot reports an error", async () => {
    const hook = mountPlayingForErrors();
    await flush();
    const sessionId = sessionIdOf();

    act(() => {
      stateHandler?.({
        ...snapshotFromRequest(starts[0]),
        sessionId,
        status: "error",
        error: "player.mpv_failed: lost video",
      });
    });
    expect(hook.controls.state.phase).toBe("error");
    expect(hook.controls.state.error).toBe("player.mpv_failed: lost video");
    expect(hook.notify).toHaveBeenCalledTimes(1);
    expect(hook.notify).toHaveBeenCalledWith("error", "mpv playback failed");

    act(() => {
      exitHandler?.({
        sessionId,
        reason: "error",
        position: 10,
        duration: 100,
        error: "player.mpv_failed: lost video",
      });
    });
    expect(hook.notify).toHaveBeenCalledTimes(1);
  });
});

function mountPlayingForErrors() {
  startSnapshotFor = (request) =>
    snapshotFromRequest(request, {
      position: 10,
      duration: 100,
      volume: 50,
    });
  return mountHook();
}

describe("useMpvPlayer keyboard", () => {
  function press(target: EventTarget, init: KeyboardEventInit) {
    const event = new KeyboardEvent("keydown", {
      bubbles: true,
      cancelable: true,
      ...init,
    });
    act(() => {
      target.dispatchEvent(event);
    });
    return event;
  }

  function mountPlaying() {
    startSnapshotFor = (request) =>
      snapshotFromRequest(request, {
        position: 10,
        duration: 100,
        volume: 50,
        muted: false,
        speed: 1,
        hasWindow: true,
        isAudio: false,
      });
    return mountHook();
  }

  it("ignores keydown events already handled by a picker", async () => {
    const hook = mountPlaying();
    await flush();
    mockApi.mpvControl.mockClear();

    const event = new KeyboardEvent("keydown", {
      key: "ArrowDown",
      bubbles: true,
      cancelable: true,
    });
    event.preventDefault();
    act(() => {
      window.dispatchEvent(event);
    });

    expect(mockApi.mpvControl).not.toHaveBeenCalled();
    expect(hook.controls.state.volume).toBe(0.5);
  });

  it("executes transport, volume, speed, digit and fullscreen shortcuts", async () => {
    const hook = mountPlaying();
    await flush();
    const sessionId = sessionIdOf();

    mockApi.mpvControl.mockClear();
    const right = press(window, { key: "ArrowRight" });
    expect(right.defaultPrevented).toBe(true);
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "seek",
      seconds: 15,
    });
    expect(hook.controls.state.position).toBe(15);

    mockApi.mpvControl.mockClear();
    press(window, { key: "ArrowUp" });
    expect(mockApi.mpvControl.mock.calls).toEqual([
      [sessionId, { type: "setVolume", volume: 55 }],
      [sessionId, { type: "setMuted", muted: false }],
    ]);
    expect(hook.controls.state.volume).toBe(0.55);

    mockApi.mpvControl.mockClear();
    press(window, { key: "m" });
    expect(hook.controls.state.muted).toBe(true);

    mockApi.mpvControl.mockClear();
    press(window, { key: "k" });
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setPaused",
      paused: true,
    });
    expect(hook.controls.state.phase).toBe("paused");

    mockApi.mpvControl.mockClear();
    press(window, { key: "[" });
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setSpeed",
      speed: 0.75,
    });
    expect(hook.controls.state.speed).toBe("0.75");

    mockApi.mpvControl.mockClear();
    press(window, { key: "]" });
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setSpeed",
      speed: 1,
    });

    mockApi.mpvControl.mockClear();
    press(window, { key: "5" });
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "seek",
      seconds: 50,
    });

    mockApi.mpvControl.mockClear();
    press(window, { key: "f" });
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "setFullscreen",
      fullscreen: true,
    });
    expect(hook.controls.state.fullscreen).toBe(true);

    mockApi.mpvControl.mockClear();
    press(window, { key: "j" });
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "seek",
      seconds: 40,
    });
  });

  it("ignores editable fields, native button/range keys and modifiers; Escape closes", async () => {
    const hook = mountPlaying();
    await flush();

    const text = document.createElement("input");
    text.type = "text";
    const textarea = document.createElement("textarea");
    const select = document.createElement("select");
    const button = document.createElement("button");
    const range = document.createElement("input");
    range.type = "range";
    document.body.append(text, textarea, select, button, range);

    mockApi.mpvControl.mockClear();
    expect(press(text, { key: "k" }).defaultPrevented).toBe(false);
    expect(press(textarea, { key: " " }).defaultPrevented).toBe(false);
    expect(press(select, { key: "ArrowRight" }).defaultPrevented).toBe(false);
    expect(press(button, { key: "Enter" }).defaultPrevented).toBe(false);
    expect(press(button, { key: " ", code: "Space" }).defaultPrevented).toBe(
      false,
    );
    expect(press(range, { key: "ArrowRight" }).defaultPrevented).toBe(false);
    expect(
      press(window, { key: "ArrowRight", ctrlKey: true }).defaultPrevented,
    ).toBe(false);
    expect(mockApi.mpvControl).not.toHaveBeenCalled();
    expect(hook.controls.state.position).toBe(10);

    // Non-arrow shortcuts still work while a range slider is focused.
    press(range, { key: "l" });
    expect(mockApi.mpvControl).toHaveBeenCalledWith(
      expect.any(String),
      { type: "seek", seconds: 20 },
    );

    mockApi.mpvControl.mockClear();
    press(text, { key: "Escape" });
    expect(hook.onClose).toHaveBeenCalledTimes(1);
    expect(hook.controls.state.phase).toBe("closed");
    expect(mockApi.stopMpvPlayback).toHaveBeenCalledTimes(1);

    text.remove();
    textarea.remove();
    select.remove();
    button.remove();
    range.remove();
  });

  it("replays with Space/K when ended", async () => {
    const hook = mountPlaying();
    await flush();
    const sessionId = sessionIdOf();

    act(() => {
      exitHandler?.({
        sessionId,
        reason: "eof",
        position: 10,
        duration: 100,
        error: null,
      });
    });
    expect(hook.controls.state.phase).toBe("ended");

    mockApi.mpvControl.mockClear();
    press(window, { key: " ", code: "Space" });
    expect(mockApi.mpvControl).toHaveBeenCalledWith(sessionId, {
      type: "replay",
    });
    expect(hook.controls.state.phase).toBe("playing");
  });
});
