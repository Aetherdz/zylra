import { useCallback, useEffect, useReducer, useRef, useState } from "react";
import type { UnlistenFn } from "@tauri-apps/api/event";
import { api, listenMpvExit, listenMpvState } from "./api";
import { errorMessage } from "./errors";
import type { TFunction } from "./i18n";
import {
  INITIAL_MPV_UI_STATE,
  PLAYER_SPEEDS,
  canMpvFullscreen,
  mpvReducer,
  nextMpvShortcut,
} from "./mpvPlayer";
import {
  formatTime,
  loadPositions,
  loadPrefs,
  persistPosition,
  pickerValueToSpeed,
  resumeTarget,
  savePrefs,
  speedToPickerValue,
  uiVolumeToMpv,
  type PlayerPrefs,
} from "./playerStorage";
import type {
  MediaStreamInfo,
  MpvControlAction,
  MpvExitInfo,
  MpvSessionState,
  MpvStartOptions,
  MpvUiState,
} from "./types";

export interface UseMpvPlayerOptions {
  media: MediaStreamInfo;
  t: TFunction;
  notify: (kind: "info" | "error" | "success", text: string) => void;
  onClose: () => void;
}

export interface MpvPlayerControls {
  state: MpvUiState;
  /** Scrub preview while dragging, otherwise the live state position. */
  position: number;
  canSeek: boolean;
  canFullscreen: boolean;
  togglePlay(): void;
  seekBy(delta: number): void;
  previewSeek(seconds: number): void;
  commitSeek(seconds: number): void;
  /** UI 0..1 volume. */
  setVolume(value: number): void;
  toggleMute(): void;
  setSpeed(value: string): void;
  cycleSpeed(direction: 1 | -1): void;
  toggleLoop(): void;
  toggleFullscreen(): void;
  replay(): void;
  showWindow(): void;
  close(): void;
}

interface SessionRuntime {
  sessionId: string | null;
  started: boolean;
  terminal: boolean;
  closed: boolean;
  stopSent: boolean;
  phase: MpvUiState["phase"];
  position: number;
  duration: number;
}

const MISSING_SOURCE_ERROR = "player.mpv_failed: missing media source";
const GENERIC_MPV_ERROR = "player.mpv_failed: playback failed";

function clampUnit(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
}

function normalizeError(error: unknown): string {
  let text = "";
  if (typeof error === "string") text = error;
  else if (error instanceof Error) text = error.message;
  else if (error != null) text = String(error);
  const trimmed = text.trim();
  if (!trimmed) return GENERIC_MPV_ERROR;
  // Backend errors already use the stable "code: detail" shape. Normalising
  // to that prefix keeps errorMessage able to translate the code.
  if (/^[a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+:/.test(trimmed)) return trimmed;
  return `${GENERIC_MPV_ERROR} (${trimmed})`;
}

function generateSessionId(): string {
  const cryptoObj =
    typeof globalThis !== "undefined" ? globalThis.crypto : undefined;
  if (cryptoObj && typeof cryptoObj.randomUUID === "function") {
    try {
      return cryptoObj.randomUUID();
    } catch {
      // Fall through to the manual generator.
    }
  }
  const alphabet =
    "ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789_-";
  let out = "";
  for (let index = 0; index < 24; index += 1) {
    out += alphabet[Math.floor(Math.random() * alphabet.length)];
  }
  return out;
}

function isControlPhase(phase: MpvUiState["phase"]): boolean {
  return phase === "playing" || phase === "paused";
}

export function useMpvPlayer({
  media,
  t,
  notify,
  onClose,
}: UseMpvPlayerOptions): MpvPlayerControls {
  const [state, dispatch] = useReducer(mpvReducer, INITIAL_MPV_UI_STATE);
  const [preview, setPreview] = useState<number | null>(null);

  const [saved] = useState(() => ({
    positions: loadPositions(),
    prefs: loadPrefs(),
  }));

  const stateRef = useRef(state);
  stateRef.current = state;
  const tRef = useRef(t);
  tRef.current = t;
  const notifyRef = useRef(notify);
  notifyRef.current = notify;
  const onCloseRef = useRef(onClose);
  onCloseRef.current = onClose;

  const mediaKey = media.filePath || media.url;
  const mediaKeyRef = useRef(mediaKey);
  mediaKeyRef.current = mediaKey;

  const runtimeRef = useRef<SessionRuntime>({
    sessionId: null,
    started: false,
    terminal: false,
    closed: false,
    stopSent: false,
    phase: "starting",
    position: 0,
    duration: 0,
  });
  const applySnapshotRef = useRef<((payload: MpvSessionState) => void) | null>(
    null,
  );
  const closedRef = useRef(false);
  const restoredToastRef = useRef(false);
  const errorNotifiedRef = useRef<string | null>(null);
  const lastPersistAtRef = useRef(0);

  const sendControl = useCallback(
    (sessionId: string | null, action: MpvControlAction) => {
      if (!sessionId) return;
      void api.mpvControl(sessionId, action).catch(() => {
        // A rejected invoke leaves the optimistic UI without a matching mpv
        // event. Pull the authoritative session snapshot and reconcile.
        void api
          .mpvStatus()
          .then((status) => {
            if (status.session?.sessionId !== sessionId) return;
            applySnapshotRef.current?.(status.session);
          })
          .catch(() => undefined);
      });
    },
    [],
  );

  const stopBestEffort = useCallback((runtime: SessionRuntime) => {
    if (runtime.stopSent || runtime.terminal || !runtime.started) return;
    if (!runtime.sessionId) return;
    runtime.stopSent = true;
    void api.stopMpvPlayback(runtime.sessionId).catch(() => undefined);
  }, []);

  const notifyErrorOnce = useCallback((key: string, raw: string) => {
    if (errorNotifiedRef.current === key) return;
    errorNotifiedRef.current = key;
    const translate = tRef.current;
    notifyRef.current(
      "error",
      errorMessage(translate, raw, translate("playerMpvFailed")),
    );
  }, []);

  const persistPrefs = useCallback(
    (values: Pick<MpvUiState, "volume" | "muted" | "speed" | "loop">) => {
      const isPreset = PLAYER_SPEEDS.some(
        (entry) => entry.value === values.speed,
      );
      // Arbitrary (non-preset) speeds live only in UI state; never overwrite
      // the saved preset speed with them.
      const speed = isPreset ? values.speed : saved.prefs.speed;
      const prefs: PlayerPrefs = {
        volume: clampUnit(values.volume),
        muted: Boolean(values.muted),
        speed,
        loop: Boolean(values.loop),
      };
      saved.prefs = prefs;
      savePrefs(prefs);
    },
    [saved],
  );

  const commitSeekTo = useCallback(
    (seconds: number) => {
      const current = stateRef.current;
      if (!isControlPhase(current.phase) || current.duration <= 0) return;
      if (!Number.isFinite(seconds)) return;
      const target = Math.min(current.duration, Math.max(0, seconds));
      dispatch({
        type: "optimistic",
        sessionId: current.sessionId ?? undefined,
        patch: { position: target },
      });
      const runtime = runtimeRef.current;
      if (runtime.sessionId && !runtime.closed) runtime.position = target;
      lastPersistAtRef.current = Date.now();
      persistPosition(
        saved.positions,
        mediaKeyRef.current,
        target,
        current.duration,
      );
      sendControl(current.sessionId, { type: "seek", seconds: target });
    },
    [saved, sendControl],
  );

  const previewSeek = useCallback((seconds: number) => {
    const current = stateRef.current;
    if (!isControlPhase(current.phase) || current.duration <= 0) return;
    if (!Number.isFinite(seconds)) return;
    setPreview(Math.min(current.duration, Math.max(0, seconds)));
  }, []);

  const commitSeek = useCallback(
    (seconds: number) => {
      setPreview(null);
      commitSeekTo(seconds);
    },
    [commitSeekTo],
  );

  const seekBy = useCallback(
    (delta: number) => {
      const current = stateRef.current;
      if (!Number.isFinite(delta)) return;
      if (!isControlPhase(current.phase) || current.duration <= 0) return;
      commitSeekTo(current.position + delta);
    },
    [commitSeekTo],
  );

  const replay = useCallback(() => {
    const current = stateRef.current;
    if (current.phase !== "ended") return;
    dispatch({ type: "replay", sessionId: current.sessionId ?? undefined });
    const runtime = runtimeRef.current;
    runtime.phase = "playing";
    runtime.position = 0;
    runtime.terminal = false;
    setPreview(null);
    sendControl(current.sessionId, { type: "replay" });
  }, [sendControl]);

  const togglePlay = useCallback(() => {
    const current = stateRef.current;
    if (current.phase === "ended") {
      replay();
      return;
    }
    if (!isControlPhase(current.phase)) return;
    const paused = current.phase === "playing";
    const nextPhase = paused ? "paused" : "playing";
    dispatch({
      type: "optimistic",
      sessionId: current.sessionId ?? undefined,
      patch: { phase: nextPhase },
    });
    const runtime = runtimeRef.current;
    if (isControlPhase(runtime.phase)) runtime.phase = nextPhase;
    sendControl(current.sessionId, { type: "setPaused", paused });
  }, [replay, sendControl]);

  const setVolume = useCallback(
    (value: number) => {
      const current = stateRef.current;
      if (!isControlPhase(current.phase)) return;
      if (!Number.isFinite(value)) return;
      const next = clampUnit(value);
      const muted = next === 0;
      dispatch({
        type: "optimistic",
        sessionId: current.sessionId ?? undefined,
        patch: { volume: next, muted },
      });
      persistPrefs({
        volume: next,
        muted,
        speed: current.speed,
        loop: current.loop,
      });
      sendControl(current.sessionId, {
        type: "setVolume",
        volume: uiVolumeToMpv(next),
      });
      sendControl(current.sessionId, { type: "setMuted", muted });
    },
    [persistPrefs, sendControl],
  );

  const toggleMute = useCallback(() => {
    const current = stateRef.current;
    if (!isControlPhase(current.phase)) return;
    const restore = current.muted || current.volume === 0;
    let nextVolume = current.volume;
    let nextMuted: boolean;
    if (restore) {
      if (current.volume === 0) nextVolume = 0.6;
      nextMuted = false;
    } else {
      nextMuted = true;
    }
    dispatch({
      type: "optimistic",
      sessionId: current.sessionId ?? undefined,
      patch: { volume: nextVolume, muted: nextMuted },
    });
    persistPrefs({
      volume: nextVolume,
      muted: nextMuted,
      speed: current.speed,
      loop: current.loop,
    });
    // Volume first, then mute state so mpv ends up in the requested state.
    sendControl(current.sessionId, {
      type: "setVolume",
      volume: uiVolumeToMpv(nextVolume),
    });
    sendControl(current.sessionId, { type: "setMuted", muted: nextMuted });
  }, [persistPrefs, sendControl]);

  const setSpeed = useCallback(
    (value: string) => {
      const current = stateRef.current;
      if (!isControlPhase(current.phase)) return;
      if (typeof value !== "string") return;
      const trimmed = value.trim();
      if (!trimmed) return;
      const parsed = Number(trimmed);
      if (!Number.isFinite(parsed) || parsed < 0.25 || parsed > 4) return;
      const speed = speedToPickerValue(parsed);
      dispatch({
        type: "optimistic",
        sessionId: current.sessionId ?? undefined,
        patch: { speed },
      });
      persistPrefs({
        volume: current.volume,
        muted: current.muted,
        speed,
        loop: current.loop,
      });
      sendControl(current.sessionId, { type: "setSpeed", speed: parsed });
    },
    [persistPrefs, sendControl],
  );

  const cycleSpeed = useCallback(
    (direction: 1 | -1) => {
      const current = stateRef.current;
      if (!isControlPhase(current.phase)) return;
      const values = PLAYER_SPEEDS.map((entry) => entry.value);
      const index = values.indexOf(current.speed);
      const base = index < 0 ? 1 : index;
      const nextIndex = Math.min(
        values.length - 1,
        Math.max(0, base + direction),
      );
      const next = values[nextIndex];
      dispatch({
        type: "optimistic",
        sessionId: current.sessionId ?? undefined,
        patch: { speed: next },
      });
      persistPrefs({
        volume: current.volume,
        muted: current.muted,
        speed: next,
        loop: current.loop,
      });
      sendControl(current.sessionId, {
        type: "setSpeed",
        speed: pickerValueToSpeed(next),
      });
    },
    [persistPrefs, sendControl],
  );

  const toggleLoop = useCallback(() => {
    const current = stateRef.current;
    if (!isControlPhase(current.phase)) return;
    const loop = !current.loop;
    dispatch({
      type: "optimistic",
      sessionId: current.sessionId ?? undefined,
      patch: { loop },
    });
    persistPrefs({
      volume: current.volume,
      muted: current.muted,
      speed: current.speed,
      loop,
    });
    sendControl(current.sessionId, { type: "setLoop", loop });
  }, [persistPrefs, sendControl]);

  const toggleFullscreen = useCallback(() => {
    const current = stateRef.current;
    if (!canMpvFullscreen(current)) return;
    const fullscreen = !current.fullscreen;
    dispatch({
      type: "optimistic",
      sessionId: current.sessionId ?? undefined,
      patch: { fullscreen },
    });
    sendControl(current.sessionId, { type: "setFullscreen", fullscreen });
  }, [sendControl]);

  const showWindow = useCallback(() => {
    const current = stateRef.current;
    if (!current.sessionId) return;
    if (
      current.phase === "idle" ||
      current.phase === "closed" ||
      current.phase === "error"
    ) {
      return;
    }
    sendControl(current.sessionId, { type: "showWindow" });
  }, [sendControl]);

  const finishClose = useCallback((runtime?: SessionRuntime) => {
    if (closedRef.current) return;
    closedRef.current = true;
    if (runtime) runtime.closed = true;
    onCloseRef.current();
  }, []);

  const close = useCallback(() => {
    if (closedRef.current) return;
    const runtime = runtimeRef.current;
    if (runtime.sessionId && !runtime.closed) {
      if (
        runtime.phase !== "ended" &&
        runtime.phase !== "error" &&
        runtime.phase !== "closed"
      ) {
        persistPosition(
          saved.positions,
          mediaKeyRef.current,
          runtime.position,
          runtime.duration,
        );
      }
      stopBestEffort(runtime);
    }
    dispatch({ type: "close" });
    setPreview(null);
    finishClose(runtimeRef.current);
  }, [finishClose, saved, stopBestEffort]);

  // Main session lifecycle: register the mpv event listeners, await both, and
  // only then start the backend session. StrictMode's discarded first pass
  // unsubscribes without starting anything.
  const sourceKind = media.source?.kind ?? null;
  const sourceId = media.source?.id ?? null;
  useEffect(() => {
    let disposed = false;
    let unlistenState: UnlistenFn | null = null;
    let unlistenExit: UnlistenFn | null = null;
    let gotStateEvent = false;

    const runtime: SessionRuntime = {
      sessionId: null,
      started: false,
      terminal: false,
      closed: false,
      stopSent: false,
      phase: "starting",
      position: 0,
      duration: 0,
    };
    runtimeRef.current = runtime;
    applySnapshotRef.current = null;
    closedRef.current = false;
    restoredToastRef.current = false;
    lastPersistAtRef.current = 0;
    setPreview(null);

    const source = media.source;
    if (!source) {
      runtime.phase = "error";
      const missingKey = `missing:${mediaKey}:${String(sourceKind)}:${String(sourceId)}`;
      const sessionId = generateSessionId();
      dispatch({
        type: "start",
        sessionId,
        restoredFrom: 0,
        prefs: saved.prefs,
        isAudio: media.isAudio,
      });
      dispatch({
        type: "failed",
        error: MISSING_SOURCE_ERROR,
        sessionId,
      });
      notifyErrorOnce(missingKey, MISSING_SOURCE_ERROR);
      return () => {
        disposed = true;
      };
    }

    const prefs = saved.prefs;
    const restoredFrom = resumeTarget(saved.positions[mediaKey]);
    const sessionId = generateSessionId();
    runtime.sessionId = sessionId;

    const applySnapshot = (payload: MpvSessionState) => {
      if (disposed || runtime.closed) return;
      if (payload.sessionId !== sessionId) return;
      const previousPhase = runtime.phase;
      runtime.phase = payload.status;
      if (payload.status === "ended") {
        runtime.position = 0;
        setPreview(null);
      } else {
        runtime.position =
          Number.isFinite(payload.position) && payload.position > 0
            ? payload.position
            : 0;
      }
      if (Number.isFinite(payload.duration) && payload.duration > 0) {
        runtime.duration = payload.duration;
      }
      dispatch({ type: "snapshot", snapshot: payload });

      const now = Date.now();
      if (payload.status === "ended") {
        lastPersistAtRef.current = now;
        persistPosition(saved.positions, mediaKey, 0, payload.duration, true);
      } else if (payload.status === "paused") {
        if (previousPhase !== "paused") {
          lastPersistAtRef.current = now;
          persistPosition(
            saved.positions,
            mediaKey,
            runtime.position,
            runtime.duration,
          );
        }
      } else if (payload.status === "playing") {
        if (now - lastPersistAtRef.current >= 5000) {
          lastPersistAtRef.current = now;
          persistPosition(
            saved.positions,
            mediaKey,
            runtime.position,
            runtime.duration,
          );
        }
      } else if (payload.status === "error") {
        notifyErrorOnce(sessionId, payload.error || GENERIC_MPV_ERROR);
      }

      if (
        !restoredToastRef.current &&
        restoredFrom > 0 &&
        (payload.status === "playing" || payload.status === "paused")
      ) {
        restoredToastRef.current = true;
        notifyRef.current(
          "info",
          tRef.current("playerResumed", { time: formatTime(restoredFrom) }),
        );
      }
    };
    applySnapshotRef.current = applySnapshot;

    const onState = (payload: MpvSessionState) => {
      if (disposed) return;
      if (payload.sessionId !== sessionId) return;
      gotStateEvent = true;
      applySnapshot(payload);
    };

    const onExit = (payload: MpvExitInfo) => {
      if (disposed || runtime.closed) return;
      if (payload.sessionId !== sessionId) return;
      if (runtime.terminal) return;
      switch (payload.reason) {
        case "stopped":
          return;
        case "quit": {
          const wasEnded = runtime.phase === "ended";
          const exitPosition =
            Number.isFinite(payload.position) && payload.position > 0
              ? payload.position
              : runtime.position;
          const exitDuration =
            Number.isFinite(payload.duration) && payload.duration > 0
              ? payload.duration
              : runtime.duration;
          const nearEnd =
            exitDuration > 0 && exitPosition >= exitDuration - 2;
          if (wasEnded || nearEnd) {
            persistPosition(saved.positions, mediaKey, 0, exitDuration, true);
          } else {
            persistPosition(
              saved.positions,
              mediaKey,
              exitPosition,
              exitDuration,
            );
          }
          runtime.terminal = true;
          runtime.position = exitPosition;
          runtime.duration = exitDuration;
          runtime.phase = "closed";
          dispatch({ type: "exited", exit: payload });
          finishClose(runtime);
          return;
        }
        case "eof": {
          runtime.terminal = true;
          runtime.phase = "ended";
          runtime.position = 0;
          if (Number.isFinite(payload.duration) && payload.duration > 0) {
            runtime.duration = payload.duration;
          }
          setPreview(null);
          persistPosition(saved.positions, mediaKey, 0, runtime.duration, true);
          dispatch({ type: "exited", exit: payload });
          return;
        }
        case "error": {
          runtime.terminal = true;
          runtime.phase = "error";
          const raw = payload.error || GENERIC_MPV_ERROR;
          dispatch({
            type: "exited",
            exit: { ...payload, error: raw },
          });
          notifyErrorOnce(sessionId, raw);
          return;
        }
        default:
          return;
      }
    };

    const flushPosition = () => {
      if (runtime.closed || runtime.terminal) return;
      if (
        runtime.phase === "ended" ||
        runtime.phase === "error" ||
        runtime.phase === "closed"
      ) {
        return;
      }
      persistPosition(
        saved.positions,
        mediaKey,
        runtime.position,
        runtime.duration,
      );
    };
    const onPageHide = () => flushPosition();
    const onVisibility = () => {
      if (document.hidden) flushPosition();
    };
    window.addEventListener("pagehide", onPageHide);
    document.addEventListener("visibilitychange", onVisibility);

    const begin = async () => {
      try {
        const [unState, unExit] = await Promise.all([
          listenMpvState(onState),
          listenMpvExit(onExit),
        ]);
        if (disposed || runtime.closed) {
          unState();
          unExit();
          return;
        }
        unlistenState = unState;
        unlistenExit = unExit;
        if (closedRef.current) {
          unState();
          unExit();
          unlistenState = null;
          unlistenExit = null;
          return;
        }

        dispatch({
          type: "start",
          sessionId,
          restoredFrom,
          prefs,
          isAudio: media.isAudio,
        });
        runtime.phase = "starting";
        runtime.started = true;

        const options: MpvStartOptions = {
          startSeconds: restoredFrom,
          volume: uiVolumeToMpv(prefs.volume),
          muted: prefs.muted,
          speed: pickerValueToSpeed(prefs.speed),
          loop: prefs.loop,
        };
        const snapshot = await api.startMpvPlayback({
          sessionId,
          source,
          options,
        });
        if (disposed || runtime.closed) {
          // Closing/unmounting while start was in flight may have raced the
          // first stop before the backend registered the session. Retry once
          // the start command has resolved so mpv cannot stay orphaned.
          void api.stopMpvPlayback(sessionId).catch(() => undefined);
          return;
        }
        if (snapshot && snapshot.sessionId === sessionId && !gotStateEvent) {
          applySnapshot(snapshot);
        }
      } catch (error) {
        if (disposed || runtime.closed || closedRef.current) return;
        const raw = normalizeError(error);
        runtime.started = false;
        runtime.phase = "error";
        dispatch({ type: "failed", error: raw, sessionId });
        notifyErrorOnce(sessionId, raw);
      }
    };
    void begin();

    return () => {
      disposed = true;
      if (applySnapshotRef.current === applySnapshot) {
        applySnapshotRef.current = null;
      }
      if (unlistenState) {
        unlistenState();
        unlistenState = null;
      }
      if (unlistenExit) {
        unlistenExit();
        unlistenExit = null;
      }
      window.removeEventListener("pagehide", onPageHide);
      document.removeEventListener("visibilitychange", onVisibility);
      if (!runtime.closed) {
        flushPosition();
        if (!runtime.terminal) stopBestEffort(runtime);
      }
    };
    // Media identity restarts the session; callbacks are read from refs.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [mediaKey, media.url, sourceKind, sourceId]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      const current = stateRef.current;
      const intent = nextMpvShortcut(
        {
          key: event.key,
          code: event.code,
          shiftKey: event.shiftKey,
          ctrlKey: event.ctrlKey,
          metaKey: event.metaKey,
          altKey: event.altKey,
          target: event.target,
        },
        {
          phase: current.phase,
          duration: current.duration,
          volume: current.volume,
          muted: current.muted,
          isAudio: current.isAudio,
          hasWindow: current.hasWindow,
          speed: current.speed,
        },
      );
      if (!intent) return;
      if (intent.type === "close") {
        close();
        return;
      }
      event.preventDefault();
      switch (intent.type) {
        case "togglePlay":
          togglePlay();
          break;
        case "replay":
          replay();
          break;
        case "seekBy":
          seekBy(intent.delta);
          break;
        case "volumeBy": {
          const latest = stateRef.current;
          if (!isControlPhase(latest.phase)) break;
          const base = latest.muted ? 0 : latest.volume;
          const next = Math.min(
            1,
            Math.max(0, Math.round((base + intent.delta) * 100) / 100),
          );
          setVolume(next);
          break;
        }
        case "cycleSpeed":
          cycleSpeed(intent.direction);
          break;
        case "seekFraction": {
          const latest = stateRef.current;
          if (latest.duration > 0) {
            commitSeek(latest.duration * intent.fraction);
          }
          break;
        }
        case "toggleMute":
          toggleMute();
          break;
        case "toggleFullscreen":
          toggleFullscreen();
          break;
        default:
          break;
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    close,
    togglePlay,
    replay,
    seekBy,
    setVolume,
    cycleSpeed,
    commitSeek,
    toggleMute,
    toggleFullscreen,
  ]);

  return {
    state,
    position: preview ?? state.position,
    canSeek: isControlPhase(state.phase) && state.duration > 0,
    canFullscreen: canMpvFullscreen(state),
    togglePlay,
    seekBy,
    previewSeek,
    commitSeek,
    setVolume,
    toggleMute,
    setSpeed,
    cycleSpeed,
    toggleLoop,
    toggleFullscreen,
    replay,
    showWindow,
    close,
  };
}
