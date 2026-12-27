// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import type { TFunction } from "../i18n";
import type { MediaSourceRef, MediaStreamInfo, MpvUiState } from "../types";
import { useMpvPlayer, type MpvPlayerControls } from "../useMpvPlayer";
import { MpvPlayerModal } from "./MpvPlayerModal";

vi.mock("../api", () => ({
  thumbnailSource: (value: string) => {
    const trimmed = value.trim();
    if (/^https?:\/\//i.test(trimmed)) return "";
    return trimmed;
  },
  api: {
    openExternalPath: vi.fn().mockResolvedValue(undefined),
  },
}));

vi.mock("../mpvPlayer", () => ({
  PLAYER_SPEEDS: [
    { value: "0.75", label: "0.75x" },
    { value: "1", label: "1.0x" },
    { value: "1.25", label: "1.25x" },
    { value: "1.5", label: "1.5x" },
    { value: "2", label: "2.0x" },
  ],
}));

vi.mock("../playerStorage", () => ({
  baseName: (path: string) => {
    const parts = path.split(/[\\/]/);
    return parts[parts.length - 1] || path;
  },
  formatTime: (seconds: number) => {
    if (!Number.isFinite(seconds) || seconds < 0) return "0:00";
    const total = Math.floor(seconds);
    const hours = Math.floor(total / 3600);
    const minutes = Math.floor((total % 3600) / 60);
    const secs = String(total % 60).padStart(2, "0");
    return hours > 0
      ? `${hours}:${String(minutes).padStart(2, "0")}:${secs}`
      : `${minutes}:${secs}`;
  },
}));

vi.mock("../useMpvPlayer", () => ({
  useMpvPlayer: vi.fn(),
}));

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

const translations: Record<string, string> = {
  playerTitle: "Media player",
  playerAudio: "Audio",
  playerVideo: "Video",
  playerMpv: "MPV",
  playerFullscreen: "Fullscreen",
  playerSpeed: "Speed",
  openExternal: "Open externally",
  close: "Close",
  playerMpvFailed: "mpv failed to play this file",
  playerMpvFallback: "Play in browser instead",
  playerFinished: "Finished",
  playerReplay: "Replay",
  playerMpvStarting: "Starting mpv…",
  playerMpvWindowPaused: "mpv window paused",
  playerMpvWindowPlaying: "Playing in mpv window",
  playerMpvShowWindow: "Show mpv window",
  playerPlay: "Play",
  playerPause: "Pause",
  playerBack10: "Back 10 seconds",
  playerForward10: "Forward 10 seconds",
  playerLoop: "Repeat",
  playerSeek: "Playback position",
  playerVolume: "Volume",
  playerMute: "Mute",
  playerUnmute: "Unmute",
  playerLoading: "Loading media…",
  playerKeysHint: "Space play or pause · J/L seek 10s · M mute · F fullscreen",
  "error.player.mpv_unavailable":
    "mpv is not available on this computer. Play in the built-in player instead.",
  "error.player.mpv_failed":
    "mpv could not play this file. Try the built-in player or open it externally.",
};

const t = ((key: string, vars?: Record<string, string | number>) => {
  if (key === "playerResumed") return `Resumed from ${vars?.time ?? ""}`;
  return translations[key] ?? key;
}) as unknown as TFunction;

const VIDEO_SOURCE: MediaSourceRef = { kind: "queue", id: 7 };

function makeState(overrides: Partial<MpvUiState> = {}): MpvUiState {
  return {
    phase: "playing",
    sessionId: "session-1",
    position: 30,
    duration: 120,
    buffering: false,
    volume: 0.8,
    muted: false,
    speed: "1",
    loop: false,
    fullscreen: false,
    hasWindow: true,
    isAudio: false,
    restoredFrom: 0,
    error: null,
    lastExit: null,
    ...overrides,
  } as MpvUiState;
}

function makeControls(
  stateOverrides: Partial<MpvUiState> = {},
  methodOverrides: Partial<MpvPlayerControls> = {},
): MpvPlayerControls {
  const state = makeState(stateOverrides);
  const active = state.phase === "playing" || state.phase === "paused";
  return {
    state,
    position: state.position,
    canSeek: active && state.duration > 0,
    canFullscreen: active && !state.isAudio && state.hasWindow,
    togglePlay: vi.fn(),
    seekBy: vi.fn(),
    previewSeek: vi.fn(),
    commitSeek: vi.fn(),
    setVolume: vi.fn(),
    toggleMute: vi.fn(),
    setSpeed: vi.fn(),
    cycleSpeed: vi.fn(),
    toggleLoop: vi.fn(),
    toggleFullscreen: vi.fn(),
    replay: vi.fn(),
    showWindow: vi.fn(),
    close: vi.fn(),
    ...methodOverrides,
  };
}

function makeMedia(overrides: Partial<MediaStreamInfo> = {}): MediaStreamInfo {
  return {
    url: "https://example.test/media/video.mp4",
    mime: "video/mp4",
    title: "Test clip",
    isAudio: false,
    transcoded: true,
    filePath: "/home/user/Videos/clip.mp4",
    thumbnail: "",
    subtitles: [],
    backend: "mpv",
    source: VIDEO_SOURCE,
    ...overrides,
  } as MediaStreamInfo;
}

const mockedUseMpvPlayer = vi.mocked(useMpvPlayer);
const openExternalMock = vi.mocked(api.openExternalPath);
const cleanups: Array<() => void> = [];

function renderModal(
  options: {
    media?: Partial<MediaStreamInfo>;
    state?: Partial<MpvUiState>;
    controls?: Partial<MpvPlayerControls>;
    position?: number;
  } = {},
) {
  const controls = makeControls(options.state, options.controls);
  if (options.position !== undefined) controls.position = options.position;
  mockedUseMpvPlayer.mockReturnValue(controls);
  const media = makeMedia(options.media);
  const onClose = vi.fn();
  const notify = vi.fn();
  const onRequestHtml5 = vi.fn();
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  act(() => {
    root.render(
      <MpvPlayerModal
        t={t}
        media={media}
        onClose={onClose}
        notify={notify}
        onRequestHtml5={onRequestHtml5}
      />,
    );
  });
  cleanups.push(() => {
    act(() => root.unmount());
    container.remove();
  });
  return { container, media, controls, onClose, notify, onRequestHtml5 };
}

function buttonByLabel(root: ParentNode, label: string): HTMLButtonElement {
  const match = Array.from(root.querySelectorAll("button")).find(
    (button) => button.getAttribute("aria-label") === label,
  );
  if (!match) throw new Error(`No button with aria-label="${label}"`);
  return match;
}

function buttonByText(root: ParentNode, text: string): HTMLButtonElement {
  const match = Array.from(root.querySelectorAll("button")).find(
    (button) => button.textContent?.trim() === text,
  );
  if (!match) throw new Error(`No button with text "${text}"`);
  return match;
}

function hasButtonLabel(root: ParentNode, label: string): boolean {
  return Array.from(root.querySelectorAll("button")).some(
    (button) => button.getAttribute("aria-label") === label,
  );
}

function hasButtonText(root: ParentNode, text: string): boolean {
  return Array.from(root.querySelectorAll("button")).some(
    (button) => button.textContent?.trim() === text,
  );
}

function click(element: HTMLElement) {
  act(() => {
    element.click();
  });
}

function setRangeInput(input: HTMLInputElement, value: string) {
  const setter = Object.getOwnPropertyDescriptor(
    HTMLInputElement.prototype,
    "value",
  )?.set;
  setter?.call(input, value);
  input.dispatchEvent(new Event("input", { bubbles: true }));
  input.dispatchEvent(new Event("change", { bubbles: true }));
}

beforeEach(() => {
  vi.clearAllMocks();
  openExternalMock.mockResolvedValue(undefined);
});

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  document.body.innerHTML = "";
});

describe("MpvPlayerModal", () => {
  it("renders the video stage with mpv badge, poster, status and no media elements", () => {
    const m = renderModal({
      media: { thumbnail: "data:image/png;base64,cover" },
      state: { restoredFrom: 75 },
    });

    expect(m.container.querySelectorAll("video, audio")).toHaveLength(0);

    const backdrop = m.container.querySelector(".modal-backdrop");
    expect(backdrop?.getAttribute("role")).toBe("dialog");
    expect(backdrop?.getAttribute("aria-modal")).toBe("true");
    expect(backdrop?.getAttribute("aria-label")).toBe("Test clip");
    expect(m.container.querySelector(".mpv-modal")).not.toBeNull();
    expect(m.container.querySelector("h2.player-title")?.textContent).toBe("Test clip");
    expect(m.container.querySelector("h2.player-title")?.getAttribute("dir")).toBe(
      "auto",
    );
    expect(m.container.querySelector(".engine-badge")?.textContent).toBe("MPV");
    expect(
      Array.from(m.container.querySelectorAll(".player-sub .player-chip")).map(
        (chip) => chip.textContent,
      ),
    ).toEqual(["Video", "Resumed from 1:15"]);
    expect(m.container.querySelector(".player-file")?.textContent).toBe("clip.mp4");
    expect(m.container.querySelector(".player-file")?.getAttribute("dir")).toBe("auto");
    expect(m.container.textContent).not.toContain("Remuxed");

    const stage = m.container.querySelector(".mpv-video-stage");
    expect(stage).not.toBeNull();
    expect(stage?.querySelector(".mpv-poster img")?.getAttribute("src")).toBe(
      "data:image/png;base64,cover",
    );
    expect(stage?.querySelector(".mpv-status")?.textContent).toContain(
      "Playing in mpv window",
    );
    expect(stage?.querySelector(".mpv-status")?.classList.contains("playing")).toBe(
      true,
    );
    expect(m.container.querySelector(".audio-stage")).toBeNull();
    expect(m.container.querySelector(".player-controls")).not.toBeNull();

    const hintItems = m.container.querySelectorAll(".player-hint-item");
    expect(Array.from(hintItems).map((item) => item.textContent)).toEqual([
      "Space play or pause",
      "J/L seek 10s",
      "M mute",
      "F fullscreen",
    ]);

    expect(mockedUseMpvPlayer).toHaveBeenCalledWith({
      media: m.media,
      t,
      notify: m.notify,
      onClose: m.onClose,
    });
  });

  it("falls back to an icon tile when no cover or title exists", () => {
    const m = renderModal({ media: { title: "", filePath: "", thumbnail: "" } });
    const poster = m.container.querySelector(".mpv-poster");
    expect(poster?.querySelector("img")).toBeNull();
    expect(poster?.querySelector("svg")).not.toBeNull();
    expect(m.container.querySelector("h2.player-title")?.textContent).toBe(
      "Media player",
    );
    expect(m.container.querySelector(".modal-backdrop")?.getAttribute("aria-label")).toBe(
      "Media player",
    );
    expect(m.container.querySelector(".player-file")).toBeNull();
  });

  it("shows the mpv window action only when a window exists and not starting", () => {
    const paused = renderModal({ state: { phase: "paused", hasWindow: true } });
    const status = paused.container.querySelector(".mpv-status");
    expect(status?.textContent).toContain("mpv window paused");
    expect(status?.classList.contains("playing")).toBe(false);
    click(buttonByText(paused.container, "Show mpv window"));
    expect(paused.controls.showWindow).toHaveBeenCalledTimes(1);

    const noWindow = renderModal({ state: { hasWindow: false } });
    expect(hasButtonText(noWindow.container, "Show mpv window")).toBe(false);

    const starting = renderModal({ state: { phase: "starting", hasWindow: true } });
    expect(hasButtonText(starting.container, "Show mpv window")).toBe(false);
  });

  it("renders the audio stage with cover art and hides fullscreen for audio", () => {
    const m = renderModal({
      media: {
        isAudio: true,
        title: "Podcast episode",
        filePath: "/home/user/Audio/episode.mp3",
        thumbnail: "data:image/png;base64,art",
      },
      state: { isAudio: true, hasWindow: false, phase: "playing", buffering: false },
    });

    expect(m.container.querySelectorAll("video, audio")).toHaveLength(0);
    const stage = m.container.querySelector(".audio-stage");
    expect(stage).not.toBeNull();
    expect(stage?.querySelector(".audio-art")?.classList.contains("playing")).toBe(
      true,
    );
    expect(stage?.querySelector(".audio-cover")?.getAttribute("src")).toBe(
      "data:image/png;base64,art",
    );
    expect(stage?.querySelector(".audio-title")?.textContent).toBe("Podcast episode");
    expect(stage?.querySelector(".audio-title")?.getAttribute("dir")).toBe("auto");
    expect(stage?.querySelector(".audio-file")?.textContent).toBe("episode.mp3");
    expect(stage?.querySelector(".audio-file")?.getAttribute("dir")).toBe("auto");
    expect(stage?.querySelector(".player-controls")).not.toBeNull();
    expect(m.container.querySelector(".mpv-video-stage")).toBeNull();
    expect(m.container.querySelector(".mpv-poster")).toBeNull();
    expect(hasButtonLabel(m.container, "Fullscreen")).toBe(false);
    expect(m.container.querySelector(".player-chip")?.textContent).toBe("Audio");
    expect(
      Array.from(m.container.querySelectorAll(".player-hint-item")).map(
        (item) => item.textContent,
      ),
    ).toEqual(["Space play or pause", "J/L seek 10s", "M mute"]);

    const paused = renderModal({
      media: { isAudio: true, thumbnail: "" },
      state: { isAudio: true, hasWindow: false, phase: "paused" },
    });
    expect(
      paused.container.querySelector(".audio-art")?.classList.contains("playing"),
    ).toBe(false);
    expect(paused.container.querySelector(".audio-art svg")).not.toBeNull();
  });

  it("wires header actions: fullscreen, speed picker, external open and close", () => {
    const m = renderModal({ state: { hasWindow: true, fullscreen: true } });

    const fullscreen = buttonByLabel(m.container, "Fullscreen");
    expect(fullscreen.getAttribute("aria-pressed")).toBe("true");
    click(fullscreen);
    expect(m.controls.toggleFullscreen).toHaveBeenCalledTimes(1);

    const trigger = buttonByLabel(m.container, "Speed");
    expect(trigger.textContent?.trim()).toBe("1.0x");
    click(trigger);
    const options = Array.from(
      document.body.querySelectorAll<HTMLButtonElement>('[role="option"]'),
    );
    expect(options.map((option) => option.textContent)).toEqual([
      "0.75x",
      "1.0x",
      "1.25x",
      "1.5x",
      "2.0x",
    ]);
    const oneFive = options.find((option) => option.textContent === "1.5x");
    expect(oneFive).toBeTruthy();
    click(oneFive!);
    expect(m.controls.setSpeed).toHaveBeenCalledWith("1.5");

    click(buttonByText(m.container, "Open externally"));
    expect(api.openExternalPath).toHaveBeenCalledWith("/home/user/Videos/clip.mp4");

    click(buttonByLabel(m.container, "Close"));
    expect(m.controls.close).toHaveBeenCalledTimes(1);
  });

  it("appends a non-preset speed to the picker options", () => {
    const m = renderModal({ state: { speed: "1.75" } });
    const trigger = buttonByLabel(m.container, "Speed");
    expect(trigger.textContent?.trim()).toBe("1.75x");
    click(trigger);
    const labels = Array.from(
      document.body.querySelectorAll('[role="option"]'),
    ).map((option) => option.textContent);
    expect(labels).toEqual([
      "0.75x",
      "1.0x",
      "1.25x",
      "1.5x",
      "2.0x",
      "1.75x",
    ]);
  });

  it("hides fullscreen and window actions when there is no mpv window", () => {
    const m = renderModal({ state: { hasWindow: false } });
    expect(hasButtonLabel(m.container, "Fullscreen")).toBe(false);
    expect(hasButtonText(m.container, "Show mpv window")).toBe(false);
    expect(m.container.querySelector(".mpv-video-stage")).not.toBeNull();
  });

  it("renders the finished panel and replay without controls", () => {
    const m = renderModal({
      state: { phase: "ended", position: 120, duration: 120 },
    });
    expect(m.container.querySelectorAll("video, audio")).toHaveLength(0);
    const panel = m.container.querySelector(".mpv-state-panel");
    expect(panel).not.toBeNull();
    expect(panel?.textContent).toContain("Finished");
    expect(panel?.querySelector(".mpv-state-icon svg")).not.toBeNull();
    expect(m.container.querySelector(".player-controls")).toBeNull();
    expect(m.container.querySelector(".mpv-video-stage")).toBeNull();
    expect(m.container.querySelector(".mpv-status")).toBeNull();
    expect(m.container.querySelector(".player-loading")).toBeNull();
    expect(m.container.querySelector(".player-hint")).toBeNull();
    click(buttonByText(m.container, "Replay"));
    expect(m.controls.replay).toHaveBeenCalledTimes(1);
  });

  it("shows the error fallback and requests the HTML5 player after closing", () => {
    const m = renderModal({
      state: { phase: "error", error: "Could not start mpv" },
      media: { source: VIDEO_SOURCE },
    });

    const fallback = m.container.querySelector(".player-fallback");
    expect(fallback).not.toBeNull();
    expect(fallback?.textContent).toContain("Could not start mpv");
    expect(m.container.querySelector(".player-controls")).toBeNull();
    expect(m.container.querySelectorAll("video, audio")).toHaveLength(0);
    // Opening the file externally stays in the header only; the stage keeps
    // the single recovery action that is unique to the mpv error.
    expect(hasButtonText(fallback!, "Open externally")).toBe(false);
    expect(hasButtonText(m.container, "Open externally")).toBe(true);
    expect(m.container.querySelector(".player-hint")).toBeNull();

    const order: string[] = [];
    vi.mocked(m.controls.close).mockImplementation(() => {
      order.push("close");
    });
    m.onRequestHtml5.mockImplementation(() => {
      order.push("html5");
    });

    click(buttonByText(fallback!, "Play in browser instead"));
    expect(order).toEqual(["close", "html5"]);
    expect(m.onRequestHtml5).toHaveBeenCalledWith(VIDEO_SOURCE);
  });

  it("uses the translated fallback and hides HTML5 fallback without a source", () => {
    const m = renderModal({
      state: { phase: "error", error: null },
      media: { source: null },
    });
    expect(m.container.querySelector(".player-fallback")?.textContent).toContain(
      "mpv failed to play this file",
    );
    expect(hasButtonText(m.container, "Play in browser instead")).toBe(false);
    expect(hasButtonText(m.container, "Open externally")).toBe(true);
  });

  it("translates tagged mpv errors in the fallback panel", () => {
    const m = renderModal({
      state: { phase: "error", error: "player.mpv_unavailable: missing binary" },
      media: { source: null },
    });
    expect(m.container.querySelector(".player-fallback")?.textContent).toContain(
      "mpv is not available on this computer. Play in the built-in player instead.",
    );
  });

  it("notifies when opening the file externally fails", async () => {
    openExternalMock.mockRejectedValueOnce(new Error("no handler"));
    const m = renderModal();
    await act(async () => {
      buttonByText(m.container, "Open externally").click();
    });
    expect(m.notify).toHaveBeenCalledWith("error", "no handler");
  });

  it("shows the starting overlay and disables transport controls", () => {
    const m = renderModal({
      state: { phase: "starting", hasWindow: true, duration: 120 },
    });
    expect(m.container.querySelectorAll("video, audio")).toHaveLength(0);
    const overlays = m.container.querySelectorAll(".player-loading[role='status']");
    expect(overlays).toHaveLength(1);
    expect(overlays[0].textContent).toContain("Starting mpv…");
    // The overlay owns the starting label; the stage must not repeat it.
    expect(m.container.querySelector(".mpv-status")).toBeNull();

    expect(buttonByLabel(m.container, "Play").disabled).toBe(true);
    for (const label of [
      "Back 10 seconds",
      "Forward 10 seconds",
      "Repeat",
      "Mute",
    ]) {
      expect(buttonByLabel(m.container, label).disabled).toBe(true);
    }
    expect(buttonByLabel(m.container, "Close").disabled).toBe(false);
    expect(hasButtonText(m.container, "Show mpv window")).toBe(false);
  });

  it("shows the buffering overlay and stops the pulse while loading", () => {
    const m = renderModal({ state: { phase: "playing", buffering: true } });
    expect(m.container.querySelectorAll("video, audio")).toHaveLength(0);
    const overlay = m.container.querySelector(".player-loading[role='status']");
    expect(overlay?.textContent).toContain("Loading media…");
    expect(m.container.querySelector(".mpv-status")?.classList.contains("playing")).toBe(
      false,
    );
    expect(m.container.querySelector(".mpv-status")?.textContent).toContain(
      "Playing in mpv window",
    );
    expect(buttonByLabel(m.container, "Pause").disabled).toBe(false);
  });

  it("previews seek changes and commits them once on keyup", () => {
    const m = renderModal({
      state: { phase: "playing", position: 30, duration: 120 },
    });
    const seek = m.container.querySelector<HTMLInputElement>(
      'input.player-range[aria-label="Playback position"]',
    );
    expect(seek).not.toBeNull();
    expect(seek?.max).toBe("120");
    expect(seek?.value).toBe("30");
    expect(seek?.disabled).toBe(false);
    expect(seek?.style.getPropertyValue("--progress")).toBe("25%");
    expect(seek?.style.getPropertyValue("--buffered")).toBe("0%");
    expect(
      Array.from(m.container.querySelectorAll(".player-time")).map(
        (time) => time.textContent,
      ),
    ).toEqual(["0:30", "2:00"]);

    act(() => {
      setRangeInput(seek!, "90");
    });
    expect(m.controls.previewSeek).toHaveBeenCalledWith(90);
    expect(m.controls.commitSeek).not.toHaveBeenCalled();

    act(() => {
      seek!.dispatchEvent(
        new KeyboardEvent("keyup", { key: "ArrowRight", bubbles: true }),
      );
    });
    expect(m.controls.commitSeek).toHaveBeenCalledTimes(1);
    expect(m.controls.commitSeek).toHaveBeenCalledWith(90);

    act(() => {
      seek!.dispatchEvent(
        new KeyboardEvent("keyup", { key: "ArrowRight", bubbles: true }),
      );
    });
    expect(m.controls.commitSeek).toHaveBeenCalledTimes(1);
  });

  it("commits a pointer seek and disables the slider when seeking is unavailable", () => {
    const m = renderModal({
      state: { phase: "paused", position: 10, duration: 60 },
    });
    const seek = m.container.querySelector<HTMLInputElement>("input.player-range");
    expect(seek).not.toBeNull();
    act(() => {
      setRangeInput(seek!, "45");
    });
    expect(m.controls.previewSeek).toHaveBeenCalledWith(45);
    act(() => {
      seek!.dispatchEvent(new Event("pointerup", { bubbles: true }));
    });
    expect(m.controls.commitSeek).toHaveBeenCalledWith(45);
    expect(m.controls.commitSeek).toHaveBeenCalledTimes(1);

    const unavailable = renderModal({
      state: { phase: "playing", position: 0, duration: 0 },
      controls: { canSeek: false },
    });
    const disabledSeek =
      unavailable.container.querySelector<HTMLInputElement>("input.player-range");
    expect(disabledSeek?.disabled).toBe(true);
    expect(disabledSeek?.max).toBe("1");
    expect(disabledSeek?.value).toBe("0");
  });

  it("commits a pending seek on blur as well", () => {
    const m = renderModal({
      state: { phase: "playing", position: 10, duration: 60 },
    });
    const seek = m.container.querySelector<HTMLInputElement>("input.player-range");
    act(() => {
      setRangeInput(seek!, "25");
    });
    expect(m.controls.previewSeek).toHaveBeenCalledWith(25);
    act(() => {
      seek!.dispatchEvent(new FocusEvent("focusout", { bubbles: true }));
    });
    expect(m.controls.commitSeek).toHaveBeenCalledWith(25);
    expect(m.controls.commitSeek).toHaveBeenCalledTimes(1);
  });

  it("wires transport, loop, volume and mute controls", () => {
    const m = renderModal({
      state: { phase: "paused", loop: true, volume: 0.8, muted: false },
    });

    click(buttonByLabel(m.container, "Play"));
    expect(m.controls.togglePlay).toHaveBeenCalledTimes(1);

    click(buttonByLabel(m.container, "Back 10 seconds"));
    expect(m.controls.seekBy).toHaveBeenLastCalledWith(-10);
    click(buttonByLabel(m.container, "Forward 10 seconds"));
    expect(m.controls.seekBy).toHaveBeenLastCalledWith(10);

    const loop = buttonByLabel(m.container, "Repeat");
    expect(loop.getAttribute("aria-pressed")).toBe("true");
    expect(loop.classList.contains("on")).toBe(true);
    click(loop);
    expect(m.controls.toggleLoop).toHaveBeenCalledTimes(1);

    const mute = buttonByLabel(m.container, "Mute");
    click(mute);
    expect(m.controls.toggleMute).toHaveBeenCalledTimes(1);

    const volume = m.container.querySelector<HTMLInputElement>(
      'input[aria-label="Volume"]',
    );
    expect(volume?.value).toBe("0.8");
    expect(volume?.style.getPropertyValue("--progress")).toBe("80%");
    expect(volume?.style.getPropertyValue("--buffered")).toBe("0%");
    act(() => {
      setRangeInput(volume!, "0.35");
    });
    expect(m.controls.setVolume).toHaveBeenCalledWith(0.35);
  });

  it("switches play and pause labels with the playing phase", () => {
    const playing = renderModal({ state: { phase: "playing" } });
    expect(buttonByLabel(playing.container, "Pause")).toBeTruthy();
    expect(hasButtonLabel(playing.container, "Play")).toBe(false);
    click(buttonByLabel(playing.container, "Pause"));
    expect(playing.controls.togglePlay).toHaveBeenCalledTimes(1);

    const paused = renderModal({ state: { phase: "paused" } });
    expect(buttonByLabel(paused.container, "Play")).toBeTruthy();
    click(buttonByLabel(paused.container, "Play"));
    expect(paused.controls.togglePlay).toHaveBeenCalledTimes(1);
  });

  it("renders muted and zero-volume state", () => {
    const muted = renderModal({
      state: { muted: true, volume: 0.6, loop: false },
    });
    const volume = muted.container.querySelector<HTMLInputElement>(
      'input[aria-label="Volume"]',
    );
    expect(volume?.value).toBe("0");
    expect(volume?.style.getPropertyValue("--progress")).toBe("0%");
    click(buttonByLabel(muted.container, "Unmute"));
    expect(muted.controls.toggleMute).toHaveBeenCalledTimes(1);
    const loop = buttonByLabel(muted.container, "Repeat");
    expect(loop.getAttribute("aria-pressed")).toBe("false");
    expect(loop.classList.contains("on")).toBe(false);

    const zero = renderModal({ state: { muted: false, volume: 0 } });
    expect(hasButtonLabel(zero.container, "Unmute")).toBe(true);
    expect(hasButtonLabel(zero.container, "Mute")).toBe(false);
  });

  it("closes from the backdrop only and blurs clicked buttons on pointer up", () => {
    const m = renderModal();
    const backdrop = m.container.querySelector<HTMLElement>(".modal-backdrop");
    const modal = m.container.querySelector<HTMLElement>(".mpv-modal");
    expect(backdrop).not.toBeNull();
    expect(modal).not.toBeNull();

    act(() => {
      modal!.click();
    });
    expect(m.controls.close).not.toHaveBeenCalled();

    act(() => {
      backdrop!.click();
    });
    expect(m.controls.close).toHaveBeenCalledTimes(1);

    const closeButton = buttonByLabel(m.container, "Close");
    closeButton.focus();
    expect(document.activeElement).toBe(closeButton);
    act(() => {
      closeButton.dispatchEvent(new Event("pointerup", { bubbles: true }));
    });
    expect(document.activeElement).not.toBe(closeButton);
    expect(m.controls.close).toHaveBeenCalledTimes(1);
  });
});
