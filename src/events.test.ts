// @vitest-environment happy-dom
import { beforeEach, describe, expect, it, vi } from "vitest";
import { telemetry } from "./test/fixtures";

const bridge = vi.hoisted(() => ({
  listeners: new Map<string, (event: { payload: unknown }) => void>(),
  listenNames: [] as string[],
  unlisten: vi.fn(),
  invoke: vi.fn(),
  convertFileSrc: vi.fn(
    (path: string) => `asset-host://localhost/${encodeURIComponent(path)}`,
  ),
}));

vi.mock("@tauri-apps/api/event", () => ({
  listen: vi.fn(
    async (name: string, handler: (event: { payload: unknown }) => void) => {
      bridge.listenNames.push(name);
      bridge.listeners.set(name, handler);
      return bridge.unlisten;
    },
  ),
}));

vi.mock("@tauri-apps/api/core", () => ({
  invoke: bridge.invoke,
  convertFileSrc: bridge.convertFileSrc,
}));

async function loadApi(tauriReady: boolean) {
  bridge.listeners.clear();
  bridge.listenNames.length = 0;
  bridge.unlisten.mockClear();
  bridge.invoke.mockReset();
  bridge.convertFileSrc.mockClear();
  const scope = window as unknown as Record<string, unknown>;
  if (tauriReady) scope.__TAURI_INTERNALS__ = {};
  else delete scope.__TAURI_INTERNALS__;
  vi.resetModules();
  return import("./api");
}

function emit(name: string, payload: unknown): void {
  const listener = bridge.listeners.get(name);
  if (!listener) throw new Error(`no listener registered for ${name}`);
  listener({ payload });
}

beforeEach(() => {
  vi.clearAllMocks();
});

describe("Tauri event bridge outside Tauri", () => {
  it("returns no-op unlisteners and never registers Tauri listeners", async () => {
    const api = await loadApi(false);
    expect(api.isTauri).toBe(false);
    const handler = vi.fn();

    const unlisten = await api.listenProgressBatch(handler);
    expect(bridge.listenNames).toEqual([]);
    expect(typeof unlisten).toBe("function");
    expect(() => unlisten()).not.toThrow();
    expect(bridge.unlisten).not.toHaveBeenCalled();
    expect(handler).not.toHaveBeenCalled();

    const queueUnlisten = await api.listenQueueChanged(handler);
    expect(typeof queueUnlisten).toBe("function");
    expect(bridge.listenNames).toEqual([]);
  });
});

describe("Tauri event bridge", () => {
  it("delivers the exact progress-batch payload and returns the backend unlisten", async () => {
    const api = await loadApi(true);
    expect(api.isTauri).toBe(true);
    const handler = vi.fn();

    const unlisten = await api.listenProgressBatch(handler);
    expect(bridge.listenNames).toEqual(["progress-batch"]);
    expect(unlisten).toBe(bridge.unlisten);

    const batch = [
      telemetry({ id: 1, downloadedBytes: 512, totalBytes: 2048, speedBps: 64 }),
      telemetry({ id: 2, downloadedBytes: 0, totalBytes: 4096, speedBps: 0 }),
    ];
    emit("progress-batch", batch);

    expect(handler).toHaveBeenCalledTimes(1);
    expect(handler.mock.calls[0][0]).toBe(batch);
    expect(handler.mock.calls[0][0]).toHaveLength(2);
  });

  it("forwards zero-payload change events", async () => {
    const api = await loadApi(true);
    const queue = vi.fn();
    const history = vi.fn();
    const archive = vi.fn();
    await api.listenQueueChanged(queue);
    await api.listenHistoryChanged(history);
    await api.listenArchiveChanged(archive);

    expect(bridge.listenNames).toEqual([
      "queue-changed",
      "history-changed",
      "archive-changed",
    ]);
    emit("queue-changed", undefined);
    emit("history-changed", undefined);
    emit("archive-changed", undefined);
    expect(queue).toHaveBeenCalledTimes(1);
    expect(history).toHaveBeenCalledTimes(1);
    expect(archive).toHaveBeenCalledTimes(1);
  });

  it("forwards typed payloads for every remaining frontend event", async () => {
    const api = await loadApi(true);
    const archiveProgress = vi.fn();
    const playlistDuplicates = vi.fn();
    const downloadWarning = vi.fn();
    const remuxProgress = vi.fn();
    const updateProgress = vi.fn();
    const updateStage = vi.fn();
    const toolsUpdated = vi.fn();

    await api.listenArchiveProgress(archiveProgress);
    await api.listenPlaylistDuplicates(playlistDuplicates);
    await api.listenDownloadWarning(downloadWarning);
    await api.listenPlayerRemuxProgress(remuxProgress);
    await api.listenAppUpdateProgress(updateProgress);
    await api.listenAppUpdateStage(updateStage);
    await api.listenToolsUpdated(toolsUpdated);

    expect(bridge.listenNames).toEqual([
      "archive-progress",
      "playlist-duplicates",
      "download-warning",
      "player-remux-progress",
      "app-update-progress",
      "app-update-stage",
      "tools-updated",
    ]);

    const payloads: Record<string, unknown> = {
      "archive-progress": { jobId: 4, percent: 55, state: "running" },
      "playlist-duplicates": { count: 3 },
      "download-warning": { id: 9, code: "resume.unverified" },
      "player-remux-progress": { kind: "queue", id: 9, percent: 30 },
      "app-update-progress": { downloaded: 10, total: 100 },
      "app-update-stage": { stage: "installing" },
      "tools-updated": {
        results: [{ name: "yt-dlp", status: "updated", version: "1", path: "", message: "" }],
        anyUpdated: true,
      },
    };
    const spies = [
      [archiveProgress, "archive-progress"],
      [playlistDuplicates, "playlist-duplicates"],
      [downloadWarning, "download-warning"],
      [remuxProgress, "player-remux-progress"],
      [updateProgress, "app-update-progress"],
      [updateStage, "app-update-stage"],
      [toolsUpdated, "tools-updated"],
    ] as const;
    for (const [spy, name] of spies) {
      emit(name, payloads[name]);
      expect(spy).toHaveBeenCalledTimes(1);
      expect(spy.mock.calls[0][0]).toBe(payloads[name]);
    }
  });

  it("resolves local thumbnails through the asset protocol only in Tauri", async () => {
    const api = await loadApi(true);
    expect(api.thumbnailSource("https://example.com/poster.jpg")).toBe("");
    expect(api.thumbnailSource("data:image/png;base64,abc")).toBe(
      "data:image/png;base64,abc",
    );
    expect(api.thumbnailSource("/home/user/Downloads/poster.jpg")).toBe(
      "asset-host://localhost/%2Fhome%2Fuser%2FDownloads%2Fposter.jpg",
    );
    expect(bridge.convertFileSrc).toHaveBeenCalledWith(
      "/home/user/Downloads/poster.jpg",
    );
  });

  it("maps command wrappers to their IPC command names and payloads", async () => {
    const api = await loadApi(true);
    bridge.invoke.mockResolvedValueOnce([
      { index: 0, start: 0, end: 99, downloaded: 50 },
    ]);
    const segments = await api.api.getSegments(12);
    expect(bridge.invoke).toHaveBeenCalledWith("get_segments", { id: 12 });
    expect(segments).toEqual([{ index: 0, start: 0, end: 99, downloaded: 50 }]);

    bridge.invoke.mockResolvedValueOnce(undefined);
    await api.api.setWindowHidden(true);
    expect(bridge.invoke).toHaveBeenLastCalledWith("set_window_hidden", {
      hidden: true,
    });
  });

  it("maps media preparation and mpv command wrappers to IPC payloads", async () => {
    const api = await loadApi(true);

    bridge.invoke.mockResolvedValueOnce({} as never);
    await api.api.prepareMediaPlayback("queue", 7);
    expect(bridge.invoke).toHaveBeenLastCalledWith("prepare_media_playback", {
      kind: "queue",
      id: 7,
    });

    bridge.invoke.mockResolvedValueOnce({} as never);
    await api.api.prepareMediaPlayback("history", 3, "auto");
    expect(bridge.invoke).toHaveBeenLastCalledWith("prepare_media_playback", {
      kind: "history",
      id: 3,
    });

    bridge.invoke.mockResolvedValueOnce({} as never);
    await api.api.prepareMediaPlayback("queue", 7, "html5");
    expect(bridge.invoke).toHaveBeenLastCalledWith("prepare_media_playback", {
      kind: "queue",
      id: 7,
      backend: "html5",
    });

    const request = {
      sessionId: "s-1",
      source: { kind: "queue" as const, id: 7 },
      options: {
        startSeconds: 12,
        volume: 80,
        muted: false,
        speed: 1,
        loop: false,
      },
    };
    bridge.invoke.mockResolvedValueOnce({ sessionId: "s-1" } as never);
    const started = await api.api.startMpvPlayback(request);
    expect(bridge.invoke).toHaveBeenLastCalledWith("start_mpv_playback", {
      ...request,
    });
    expect(started).toEqual({ sessionId: "s-1" });

    bridge.invoke.mockResolvedValueOnce(undefined);
    await api.api.mpvControl("s-1", { type: "setPaused", paused: true });
    expect(bridge.invoke).toHaveBeenLastCalledWith("mpv_control", {
      sessionId: "s-1",
      action: { type: "setPaused", paused: true },
    });

    bridge.invoke.mockResolvedValueOnce(undefined);
    await api.api.stopMpvPlayback("s-1");
    expect(bridge.invoke).toHaveBeenLastCalledWith("stop_mpv_playback", {
      sessionId: "s-1",
    });

    bridge.invoke.mockResolvedValueOnce({
      available: true,
      path: "/usr/bin/mpv",
      version: "0.38.0",
      session: null,
    });
    const status = await api.api.mpvStatus();
    expect(bridge.invoke).toHaveBeenLastCalledWith("mpv_status", undefined);
    expect(status.available).toBe(true);
    expect(status.path).toBe("/usr/bin/mpv");

    bridge.invoke.mockResolvedValueOnce(undefined);
    await api.api.setPlayerFullscreen(true);
    expect(bridge.invoke).toHaveBeenLastCalledWith("set_player_fullscreen", {
      fullscreen: true,
    });
  });
});

describe("mpv event listeners", () => {
  it("subscribes to mpv-state and mpv-exit and forwards exact payloads", async () => {
    const api = await loadApi(true);
    const stateHandler = vi.fn();
    const exitHandler = vi.fn();

    const unState = await api.listenMpvState(stateHandler);
    const unExit = await api.listenMpvExit(exitHandler);
    expect(bridge.listenNames).toEqual(["mpv-state", "mpv-exit"]);
    expect(unState).toBe(bridge.unlisten);
    expect(unExit).toBe(bridge.unlisten);

    const state = {
      sessionId: "s-1",
      source: { kind: "queue", id: 7 },
      isAudio: false,
      hasWindow: true,
      status: "playing",
      position: 10,
      duration: 100,
      volume: 80,
      muted: false,
      speed: 1,
      loop: false,
      fullscreen: false,
      buffering: false,
      error: null,
    };
    emit("mpv-state", state);
    expect(stateHandler).toHaveBeenCalledTimes(1);
    expect(stateHandler.mock.calls[0][0]).toBe(state);

    const exit = {
      sessionId: "s-1",
      reason: "quit",
      position: 12,
      duration: 100,
      error: null,
    };
    emit("mpv-exit", exit);
    expect(exitHandler).toHaveBeenCalledTimes(1);
    expect(exitHandler.mock.calls[0][0]).toBe(exit);
  });

  it("returns no-op unlisteners for mpv events outside Tauri", async () => {
    const api = await loadApi(false);
    const handler = vi.fn();

    const unState = await api.listenMpvState(handler);
    const unExit = await api.listenMpvExit(handler);
    expect(bridge.listenNames).toEqual([]);
    expect(typeof unState).toBe("function");
    expect(() => unState()).not.toThrow();
    expect(() => unExit()).not.toThrow();
    expect(handler).not.toHaveBeenCalled();
  });
});
