import { mpvVolumeToUi, speedToPickerValue } from "./playerStorage";
import type {
  MpvExitInfo,
  MpvPhase,
  MpvSessionState,
  MpvUiState,
  PlayerPrefs,
} from "./types";

export { PLAYER_SPEEDS } from "./playerStorage";

export const INITIAL_MPV_UI_STATE: MpvUiState = {
  phase: "idle",
  sessionId: null,
  position: 0,
  duration: 0,
  buffering: false,
  volume: 1,
  muted: false,
  speed: "1",
  loop: false,
  fullscreen: false,
  hasWindow: false,
  isAudio: false,
  restoredFrom: 0,
  error: null,
  lastExit: null,
};

function clampUnit(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
}

function nonNegative(value: number): number {
  if (!Number.isFinite(value) || value <= 0) return 0;
  return value;
}

function sameUiState(a: MpvUiState, b: MpvUiState): boolean {
  return (
    a.phase === b.phase &&
    a.sessionId === b.sessionId &&
    Object.is(a.position, b.position) &&
    Object.is(a.duration, b.duration) &&
    a.buffering === b.buffering &&
    Object.is(a.volume, b.volume) &&
    a.muted === b.muted &&
    a.speed === b.speed &&
    a.loop === b.loop &&
    a.fullscreen === b.fullscreen &&
    a.hasWindow === b.hasWindow &&
    a.isAudio === b.isAudio &&
    Object.is(a.restoredFrom, b.restoredFrom) &&
    a.error === b.error &&
    a.lastExit === b.lastExit
  );
}

function isActivePhase(phase: MpvPhase): boolean {
  return (
    phase === "starting" ||
    phase === "playing" ||
    phase === "paused" ||
    phase === "ended"
  );
}

export type MpvOptimisticPatch = Partial<
  Pick<
    MpvUiState,
    | "phase"
    | "position"
    | "volume"
    | "muted"
    | "speed"
    | "loop"
    | "fullscreen"
    | "buffering"
  >
>;

export type MpvAction =
  | {
      type: "start";
      sessionId: string;
      restoredFrom: number;
      prefs: PlayerPrefs;
      isAudio?: boolean;
    }
  | { type: "snapshot"; snapshot: MpvSessionState }
  | { type: "optimistic"; patch: MpvOptimisticPatch; sessionId?: string }
  | { type: "failed"; error: string; sessionId?: string }
  | { type: "exited"; exit: MpvExitInfo }
  | { type: "close" }
  | { type: "replay"; sessionId?: string };

/**
 * Pure UI state machine for the external mpv session.
 *
 * `snapshot` applies backend truth for the current session, `optimistic`
 * mirrors a control action before the next snapshot arrives, and `exited`
 * reconciles the terminal exit event. Stale session ids never mutate state.
 */
export function mpvReducer(state: MpvUiState, action: MpvAction): MpvUiState {
  switch (action.type) {
    case "start": {
      if (state.phase !== "idle" && state.phase !== "error") return state;
      const next: MpvUiState = {
        phase: "starting",
        sessionId: action.sessionId,
        position: 0,
        duration: 0,
        buffering: false,
        volume: clampUnit(action.prefs.volume),
        muted: Boolean(action.prefs.muted),
        speed: action.prefs.speed || "1",
        loop: Boolean(action.prefs.loop),
        fullscreen: false,
        hasWindow: false,
        isAudio: Boolean(action.isAudio),
        restoredFrom: nonNegative(action.restoredFrom),
        error: null,
        lastExit: null,
      };
      return sameUiState(state, next) ? state : next;
    }

    case "snapshot": {
      const snap = action.snapshot;
      if (state.phase === "closed") return state;
      if (!state.sessionId || snap.sessionId !== state.sessionId) return state;
      const phase: MpvPhase = snap.status;
      const ended = snap.status === "ended";
      const error =
        snap.status === "error"
          ? snap.error ?? state.error ?? "player.mpv_failed: playback error"
          : null;
      const next: MpvUiState = {
        ...state,
        phase,
        position: ended ? 0 : nonNegative(snap.position),
        duration: nonNegative(snap.duration),
        buffering: Boolean(snap.buffering),
        volume: mpvVolumeToUi(snap.volume),
        muted: Boolean(snap.muted),
        speed: speedToPickerValue(snap.speed),
        loop: Boolean(snap.loop),
        fullscreen: Boolean(snap.fullscreen),
        hasWindow: Boolean(snap.hasWindow),
        isAudio: Boolean(snap.isAudio),
        restoredFrom: ended ? 0 : state.restoredFrom,
        error,
      };
      return sameUiState(state, next) ? state : next;
    }

    case "optimistic": {
      if (!isActivePhase(state.phase)) return state;
      if (action.sessionId !== undefined && action.sessionId !== state.sessionId) {
        return state;
      }
      const patch = action.patch;
      const next: MpvUiState = { ...state };
      if (patch.phase !== undefined) next.phase = patch.phase;
      if (patch.position !== undefined) next.position = nonNegative(patch.position);
      if (patch.volume !== undefined) next.volume = clampUnit(patch.volume);
      if (patch.muted !== undefined) next.muted = Boolean(patch.muted);
      if (patch.speed !== undefined) next.speed = String(patch.speed);
      if (patch.loop !== undefined) next.loop = Boolean(patch.loop);
      if (patch.fullscreen !== undefined) next.fullscreen = Boolean(patch.fullscreen);
      if (patch.buffering !== undefined) next.buffering = Boolean(patch.buffering);
      return sameUiState(state, next) ? state : next;
    }

    case "failed": {
      if (!isActivePhase(state.phase)) return state;
      if (action.sessionId !== undefined && action.sessionId !== state.sessionId) {
        return state;
      }
      const error = action.error || state.error || "player.mpv_failed: playback error";
      const next: MpvUiState = {
        ...state,
        phase: "error",
        error,
        lastExit: "error",
        buffering: false,
      };
      return sameUiState(state, next) ? state : next;
    }

    case "exited": {
      const exit = action.exit;
      if (state.phase === "closed") return state;
      if (!state.sessionId || exit.sessionId !== state.sessionId) return state;
      switch (exit.reason) {
        case "stopped":
          return state;
        case "quit": {
          const next: MpvUiState = {
            ...state,
            phase: "closed",
            lastExit: "quit",
            buffering: false,
          };
          return sameUiState(state, next) ? state : next;
        }
        case "eof": {
          if (state.phase === "error") return state;
          const next: MpvUiState = {
            ...state,
            phase: "ended",
            position: 0,
            restoredFrom: 0,
            lastExit: "eof",
            buffering: false,
          };
          return sameUiState(state, next) ? state : next;
        }
        case "error": {
          if (state.phase === "error") return state;
          const next: MpvUiState = {
            ...state,
            phase: "error",
            error:
              exit.error ||
              state.error ||
              "player.mpv_failed: playback failed",
            lastExit: "error",
            buffering: false,
          };
          return sameUiState(state, next) ? state : next;
        }
        default:
          return state;
      }
    }

    case "close": {
      if (state.phase === "closed") return state;
      const next: MpvUiState = {
        ...state,
        phase: "closed",
        buffering: false,
      };
      return sameUiState(state, next) ? state : next;
    }

    case "replay": {
      if (state.phase !== "ended") return state;
      if (action.sessionId !== undefined && action.sessionId !== state.sessionId) {
        return state;
      }
      const next: MpvUiState = {
        ...state,
        phase: "playing",
        position: 0,
        restoredFrom: 0,
        error: null,
        lastExit: null,
        buffering: false,
      };
      return sameUiState(state, next) ? state : next;
    }

    default:
      return state;
  }
}

export interface MpvShortcutTarget {
  tagName?: string;
  isContentEditable?: boolean;
  type?: string;
}

export interface MpvShortcutEvent {
  key: string;
  code?: string;
  shiftKey?: boolean;
  ctrlKey?: boolean;
  metaKey?: boolean;
  altKey?: boolean;
  /** KeyboardEvent.target or a structural stand-in for tests. */
  target?: unknown;
}

export interface MpvShortcutContext {
  phase: MpvPhase;
  duration: number;
  /** UI 0..1 */
  volume: number;
  muted: boolean;
  isAudio: boolean;
  hasWindow: boolean;
  speed: string;
}

/**
 * Keyboard intents produced by `nextMpvShortcut`, executed by the hook.
 * `volumeBy` carries a signed delta; the hook applies the HTML5 modal's
 * rounding (0.01), clamping and mute/unmute rules.
 */
export type MpvKeyIntent =
  | { type: "togglePlay" }
  | { type: "replay" }
  | { type: "seekBy"; delta: number }
  | { type: "volumeBy"; delta: number }
  | { type: "cycleSpeed"; direction: 1 | -1 }
  | { type: "seekFraction"; fraction: number }
  | { type: "toggleMute" }
  | { type: "toggleFullscreen" }
  | { type: "close" };

export function canMpvFullscreen(
  ctx: Pick<MpvShortcutContext, "phase" | "isAudio" | "hasWindow">,
): boolean {
  return (
    !ctx.isAudio &&
    ctx.hasWindow &&
    (ctx.phase === "playing" ||
      ctx.phase === "paused" ||
      ctx.phase === "ended")
  );
}

function isEditableTarget(target: MpvShortcutTarget | null): boolean {
  if (!target) return false;
  const tag = (target.tagName ?? "").toUpperCase();
  const isRange = tag === "INPUT" && target.type === "range";
  return Boolean(
    target.isContentEditable ||
      tag === "TEXTAREA" ||
      tag === "SELECT" ||
      (tag === "INPUT" && !isRange),
  );
}

/**
 * Ports MediaPlayerModal's keyboard guards and shortcuts to mpv's controller
 * modal. Returns an intent for the hook to execute, or null to let the native
 * browser behaviour continue.
 */
export function nextMpvShortcut(
  event: MpvShortcutEvent,
  ctx: MpvShortcutContext,
): MpvKeyIntent | null {
  // Escape always closes the controller modal, even from an editable field.
  if (event.key === "Escape") return { type: "close" };

  const target = (event.target ?? null) as MpvShortcutTarget | null;
  if (isEditableTarget(target)) return null;
  const tag = (target?.tagName ?? "").toUpperCase();
  const isRange = tag === "INPUT" && target?.type === "range";
  if (
    target &&
    isRange &&
    ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(event.key)
  ) {
    return null;
  }
  const isSpace =
    event.code === "Space" || event.key === " " || event.key === "Spacebar";
  if (tag === "BUTTON" && (isSpace || event.key === "Enter")) return null;
  if (event.ctrlKey || event.metaKey || event.altKey) return null;

  const active = ctx.phase === "playing" || ctx.phase === "paused";
  const ended = ctx.phase === "ended";
  if (!active && !ended) return null;

  const key = event.key.toLowerCase();
  if (isSpace || key === "k") {
    return ended ? { type: "replay" } : { type: "togglePlay" };
  }
  if (ended) return null;

  if (event.key === "ArrowRight") {
    return { type: "seekBy", delta: event.shiftKey ? 10 : 5 };
  }
  if (event.key === "ArrowLeft") {
    return { type: "seekBy", delta: event.shiftKey ? -10 : -5 };
  }
  if (event.key === "ArrowUp") return { type: "volumeBy", delta: 0.05 };
  if (event.key === "ArrowDown") return { type: "volumeBy", delta: -0.05 };
  if (key === "j") return { type: "seekBy", delta: -10 };
  if (key === "l") return { type: "seekBy", delta: 10 };
  if (event.key === "[") return { type: "cycleSpeed", direction: -1 };
  if (event.key === "]") return { type: "cycleSpeed", direction: 1 };
  if (/^[0-9]$/.test(event.key)) {
    if (!(ctx.duration > 0)) return null;
    return { type: "seekFraction", fraction: Number(event.key) / 10 };
  }
  if (key === "m") return { type: "toggleMute" };
  if (key === "f") {
    if (!canMpvFullscreen(ctx)) return null;
    return { type: "toggleFullscreen" };
  }
  return null;
}
