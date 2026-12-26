import type { PlayerPrefs } from "./types";

export type { PlayerPrefs };

export interface PlaybackPosition {
  t: number;
  d: number;
  at: number;
}

export interface PlayerSpeed {
  value: string;
  label: string;
}

export const PREFS_KEY = "zylra-player-prefs";
export const POSITIONS_KEY = "zylra-player-positions";
export const MAX_POSITIONS = 200;

export const PLAYER_SPEEDS: PlayerSpeed[] = [
  { value: "0.75", label: "0.75x" },
  { value: "1", label: "1.0x" },
  { value: "1.25", label: "1.25x" },
  { value: "1.5", label: "1.5x" },
  { value: "2", label: "2.0x" },
];

export const DEFAULT_PREFS: PlayerPrefs = {
  volume: 1,
  muted: false,
  speed: "1",
  loop: false,
};

/** Mirrors MediaPlayerModal's stored schema: rejects anything without a
 * finite positive time, normalises duration/timestamp to numbers. */
export function loadPositions(): Record<string, PlaybackPosition> {
  try {
    const raw = window.localStorage.getItem(POSITIONS_KEY);
    if (!raw) return {};
    const parsed = JSON.parse(raw) as Record<string, PlaybackPosition>;
    if (!parsed || typeof parsed !== "object") return {};
    const clean: Record<string, PlaybackPosition> = {};
    for (const [key, entry] of Object.entries(parsed)) {
      if (
        entry &&
        typeof entry.t === "number" &&
        Number.isFinite(entry.t) &&
        entry.t > 0
      ) {
        clean[key] = { t: entry.t, d: Number(entry.d) || 0, at: Number(entry.at) || 0 };
      }
    }
    return clean;
  } catch {
    return {};
  }
}

/** Writes at most the 200 most recently touched positions. */
export function savePositions(positions: Record<string, PlaybackPosition>): void {
  try {
    const entries = Object.entries(positions)
      .sort((a, b) => b[1].at - a[1].at)
      .slice(0, MAX_POSITIONS);
    window.localStorage.setItem(POSITIONS_KEY, JSON.stringify(Object.fromEntries(entries)));
  } catch {
    // Storage can be unavailable; playback positions simply do not persist.
  }
}

export function loadPrefs(): PlayerPrefs {
  const fallback: PlayerPrefs = { ...DEFAULT_PREFS };
  try {
    const raw = window.localStorage.getItem(PREFS_KEY);
    if (!raw) return fallback;
    const data = JSON.parse(raw) as Partial<PlayerPrefs>;
    const volume =
      typeof data.volume === "number" && Number.isFinite(data.volume)
        ? Math.min(1, Math.max(0, data.volume))
        : fallback.volume;
    const speed = PLAYER_SPEEDS.some((entry) => entry.value === data.speed)
      ? String(data.speed)
      : fallback.speed;
    return {
      volume,
      muted: Boolean(data.muted),
      speed,
      loop: Boolean(data.loop),
    };
  } catch {
    return fallback;
  }
}

export function savePrefs(prefs: PlayerPrefs): void {
  try {
    window.localStorage.setItem(
      PREFS_KEY,
      JSON.stringify({
        volume: clampUnit(prefs.volume),
        muted: Boolean(prefs.muted),
        speed: prefs.speed,
        loop: Boolean(prefs.loop),
      }),
    );
  } catch {
    // Storage can be unavailable; preferences simply do not persist.
  }
}

/**
 * Updates the in-memory position map and persists it with the same rules as
 * the built-in HTML5 player: ignore times under one second and never store a
 * time within the last two seconds (or the old resume point would reopen at
 * the very end). `clear` removes the entry instead.
 */
export function persistPosition(
  positions: Record<string, PlaybackPosition>,
  key: string,
  time: number,
  duration: number,
  clear = false,
): void {
  if (!key) return;
  if (clear) {
    delete positions[key];
  } else {
    if (!Number.isFinite(time) || time < 1) return;
    if (Number.isFinite(duration) && duration > 0 && time > duration - 2) return;
    positions[key] = {
      t: time,
      d: Number.isFinite(duration) ? duration : 0,
      at: Date.now(),
    };
  }
  savePositions(positions);
}

/**
 * Returns the saved time that should be resumed, or 0 when the saved entry is
 * too early (under five seconds) or too close to the end. Mirrors the HTML5
 * player's rule: saved.t > 5 && (duration <= 0 || saved.t < duration - 5).
 */
export function resumeTarget(
  saved: PlaybackPosition | null | undefined,
): number {
  if (!saved) return 0;
  const t = Number(saved.t);
  if (!Number.isFinite(t) || t <= 5) return 0;
  const d = Number(saved.d) || 0;
  if (d <= 0 || t < d - 5) return t;
  return 0;
}

export function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "0:00";
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = String(total % 60).padStart(2, "0");
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${secs}`
    : `${minutes}:${secs}`;
}

export function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function clampUnit(value: number): number {
  if (!Number.isFinite(value)) return 0;
  return Math.min(1, Math.max(0, value));
}

/** UI 0..1 volume -> mpv 0..100 integer volume. */
export function uiVolumeToMpv(volume: number): number {
  return Math.round(clampUnit(volume) * 100);
}

/** mpv 0..100 volume -> UI 0..1 volume. */
export function mpvVolumeToUi(volume: number): number {
  if (!Number.isFinite(volume)) return 0;
  return Math.min(1, Math.max(0, volume / 100));
}

/** Picker string ("1.25", "1.1") -> numeric playback speed (defaults to 1). */
export function pickerValueToSpeed(value: string): number {
  const parsed = Number(value);
  if (!Number.isFinite(parsed) || parsed <= 0) return 1;
  return parsed;
}

/** Numeric playback speed -> picker string; preset values stay canonical. */
export function speedToPickerValue(speed: number): string {
  if (!Number.isFinite(speed) || speed <= 0) return "1";
  for (const entry of PLAYER_SPEEDS) {
    const preset = Number(entry.value);
    if (Math.abs(preset - speed) < 1e-3) return entry.value;
  }
  return String(Math.round(speed * 1000) / 1000);
}
