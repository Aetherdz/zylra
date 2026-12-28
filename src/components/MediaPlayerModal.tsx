import {
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
  type CSSProperties,
  type SyntheticEvent,
} from "react";
import { createPortal } from "react-dom";
import { api, isTauri, thumbnailSource } from "../api";
import { errorMessage } from "../errors";
import type { TFunction } from "../i18n";
import { splitPlayerHints } from "../playerHints";
import type { MediaStreamInfo } from "../types";
import { Picker } from "./Picker";

const SPEEDS = [
  { value: "0.75", label: "0.75x" },
  { value: "1", label: "1.0x" },
  { value: "1.25", label: "1.25x" },
  { value: "1.5", label: "1.5x" },
  { value: "2", label: "2.0x" },
];

const PREFS_KEY = "zylra-player-prefs";
const POSITIONS_KEY = "zylra-player-positions";
const MAX_POSITIONS = 200;

/**
 * Stops playback and asks the engine to drop the media resource, decoder
 * sessions, buffered ranges and pending network requests. Removing the node
 * alone can leave those alive until garbage collection.
 */
function releaseMediaElement(el: HTMLMediaElement | null) {
  if (!el) return;
  try {
    el.pause();
  } catch {
    // The element may already be torn down by the engine.
  }
  try {
    if (
      typeof document !== "undefined" &&
      document.pictureInPictureElement === el &&
      typeof document.exitPictureInPicture === "function"
    ) {
      void document.exitPictureInPicture().catch(() => undefined);
    }
  } catch {
    // Picture-in-picture is unavailable on this platform/webview.
  }
  try {
    el.querySelectorAll("track").forEach((track) => track.removeAttribute("src"));
    if (el instanceof HTMLVideoElement) el.removeAttribute("poster");
    el.removeAttribute("src");
    el.load();
  } catch {
    // A detached element has nothing left to release.
  }
}

interface PlaybackPosition {
  t: number;
  d: number;
  at: number;
}

function loadPositions(): Record<string, PlaybackPosition> {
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

function savePositions(positions: Record<string, PlaybackPosition>) {
  try {
    const entries = Object.entries(positions)
      .sort((a, b) => b[1].at - a[1].at)
      .slice(0, MAX_POSITIONS);
    window.localStorage.setItem(POSITIONS_KEY, JSON.stringify(Object.fromEntries(entries)));
  } catch {
    // Storage can be unavailable; playback positions simply do not persist.
  }
}

interface PlayerPrefs {
  volume: number;
  muted: boolean;
  speed: string;
  loop: boolean;
}

function loadPrefs(): PlayerPrefs {
  const fallback: PlayerPrefs = { volume: 1, muted: false, speed: "1", loop: false };
  try {
    const raw = window.localStorage.getItem(PREFS_KEY);
    if (!raw) return fallback;
    const data = JSON.parse(raw) as Partial<PlayerPrefs>;
    const volume =
      typeof data.volume === "number" && Number.isFinite(data.volume)
        ? Math.min(1, Math.max(0, data.volume))
        : fallback.volume;
    const speed = SPEEDS.some((entry) => entry.value === data.speed)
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

function formatTime(seconds: number): string {
  if (!Number.isFinite(seconds) || seconds < 0) return "0:00";
  const total = Math.floor(seconds);
  const hours = Math.floor(total / 3600);
  const minutes = Math.floor((total % 3600) / 60);
  const secs = String(total % 60).padStart(2, "0");
  return hours > 0
    ? `${hours}:${String(minutes).padStart(2, "0")}:${secs}`
    : `${minutes}:${secs}`;
}

function baseName(path: string): string {
  const parts = path.split(/[\\/]/);
  return parts[parts.length - 1] || path;
}

function bufferedEndFor(ranges: TimeRanges, time: number): number {
  for (let index = 0; index < ranges.length; index += 1) {
    const start = ranges.start(index);
    const end = ranges.end(index);
    if (time >= start - 0.5 && time <= end) return end;
  }
  return Math.max(0, time);
}

type PlayerIconName =
  | "play"
  | "pause"
  | "back10"
  | "forward10"
  | "volume"
  | "mute"
  | "repeat"
  | "pip"
  | "fullscreen"
  | "audio"
  | "video"
  | "close";

function PlayerIcon({ name, size = 18 }: { name: PlayerIconName; size?: number }) {
  switch (name) {
    case "play":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
          <path
            d="M8 5.5v13a1 1 0 0 0 1.53.85l10-6.5a1 1 0 0 0 0-1.7l-10-6.5A1 1 0 0 0 8 5.5Z"
            fill="currentColor"
          />
        </svg>
      );
    case "pause":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" aria-hidden="true">
          <rect x="6" y="5" width="4" height="14" rx="1.2" fill="currentColor" />
          <rect x="14" y="5" width="4" height="14" rx="1.2" fill="currentColor" />
        </svg>
      );
    case "back10":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M4.5 12a7.5 7.5 0 1 0 2.2-5.3"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
          <path
            d="M4 4.5v4h4"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <text
            x="12"
            y="15"
            textAnchor="middle"
            fontSize="7"
            fontWeight="700"
            fill="currentColor"
            stroke="none"
            fontFamily="inherit"
          >
            10
          </text>
        </svg>
      );
    case "forward10":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M19.5 12a7.5 7.5 0 1 1-2.2-5.3"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
          <path
            d="M20 4.5v4h-4"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <text
            x="12"
            y="15"
            textAnchor="middle"
            fontSize="7"
            fontWeight="700"
            fill="currentColor"
            stroke="none"
            fontFamily="inherit"
          >
            10
          </text>
        </svg>
      );
    case "volume":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path d="M4 9.5v5h3.4l4.6 3.8V5.7L7.4 9.5H4Z" fill="currentColor" />
          <path
            d="M15.5 9a4.2 4.2 0 0 1 0 6M17.8 6.6a7.6 7.6 0 0 1 0 10.8"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinecap="round"
          />
        </svg>
      );
    case "mute":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path d="M4 9.5v5h3.4l4.6 3.8V5.7L7.4 9.5H4Z" fill="currentColor" />
          <path
            d="m16 9.5 5 5M21 9.5l-5 5"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
        </svg>
      );
    case "repeat":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="m17 2.5 3.5 3.5L17 9.5M3.5 11.5V10a4 4 0 0 1 4-4h13M7 21.5 3.5 18 7 14.5M20.5 12.5V14a4 4 0 0 1-4 4h-13"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );
    case "pip":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <rect
            x="3"
            y="4.5"
            width="18"
            height="15"
            rx="2.5"
            stroke="currentColor"
            strokeWidth="1.7"
          />
          <rect x="12" y="11" width="7" height="5.5" rx="1.2" fill="currentColor" />
        </svg>
      );
    case "fullscreen":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M4 9V5.5A1.5 1.5 0 0 1 5.5 4H9M15 4h3.5A1.5 1.5 0 0 1 20 5.5V9M20 15v3.5a1.5 1.5 0 0 1-1.5 1.5H15M9 20H5.5A1.5 1.5 0 0 1 4 18.5V15"
            stroke="currentColor"
            strokeWidth="1.8"
            strokeLinecap="round"
          />
        </svg>
      );
    case "video":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <rect
            x="3"
            y="5"
            width="18"
            height="14"
            rx="3"
            stroke="currentColor"
            strokeWidth="1.7"
          />
          <path d="M10 9.2v5.6l4.8-2.8L10 9.2Z" fill="currentColor" />
        </svg>
      );
    case "audio":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="M9 17.5V5.5l10-2v11.5"
            stroke="currentColor"
            strokeWidth="1.7"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
          <circle cx="6.5" cy="17.5" r="2.5" stroke="currentColor" strokeWidth="1.7" />
          <circle cx="16.5" cy="15" r="2.5" stroke="currentColor" strokeWidth="1.7" />
        </svg>
      );
    case "close":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="m6.5 6.5 11 11m0-11-11 11"
            stroke="currentColor"
            strokeWidth="1.9"
            strokeLinecap="round"
          />
        </svg>
      );
  }
}

export function MediaPlayerModal({
  t,
  media,
  onClose,
  notify,
}: {
  t: TFunction;
  media: MediaStreamInfo;
  onClose: () => void;
  notify: (kind: "info" | "error" | "success", text: string) => void;
}) {
  const mediaRef = useRef<HTMLVideoElement | HTMLAudioElement | null>(null);
  const shellRef = useRef<HTMLDivElement | null>(null);
  const positionsRef = useRef<Record<string, PlaybackPosition>>(loadPositions());
  const restoredRef = useRef(false);
  const lastPersistRef = useRef(0);
  const lastPlaybackRef = useRef({ time: 0, duration: 0 });
  const mediaKey = media.filePath || media.url;
  const mediaKeyRef = useRef(mediaKey);
  mediaKeyRef.current = mediaKey;
  const coverSource = useMemo(
    () => thumbnailSource(media.thumbnail),
    [media.thumbnail],
  );
  const [restoredFrom, setRestoredFrom] = useState(0);
  const initial = useMemo(loadPrefs, []);
  const [speed, setSpeed] = useState(initial.speed);
  const [loop, setLoop] = useState(initial.loop);
  const [volume, setVolume] = useState(initial.volume);
  const [muted, setMuted] = useState(initial.muted);
  const [errored, setErrored] = useState(false);
  const [fullscreen, setFullscreen] = useState(false);
  const fullscreenRef = useRef(false);
  const [playing, setPlaying] = useState(false);
  const [controlsVisible, setControlsVisible] = useState(true);
  const hideControlsTimerRef = useRef<number | null>(null);
  const [loading, setLoading] = useState(true);
  const [currentTime, setCurrentTime] = useState(0);
  const [duration, setDuration] = useState(0);
  const [buffered, setBuffered] = useState(0);
  const [documentVisible, setDocumentVisible] = useState(() =>
    typeof document === "undefined" ? true : !document.hidden,
  );
  const [subtitleTracks, setSubtitleTracks] = useState<
    { label: string; language: string; url: string }[]
  >([]);
  // -1 disables captions; otherwise the index of the active sidecar track.
  const [activeSubtitle, setActiveSubtitle] = useState(-1);

  const canPip =
    !media.isAudio &&
    typeof document !== "undefined" &&
    Boolean(document.pictureInPictureEnabled);

  const persistPosition = useCallback(
    (key: string, time: number, duration: number, clear = false) => {
      if (!key) return;
      if (clear) {
        delete positionsRef.current[key];
      } else {
        if (!Number.isFinite(time) || time < 1) return;
        if (Number.isFinite(duration) && duration > 0 && time > duration - 2) return;
        positionsRef.current[key] = {
          t: time,
          d: Number.isFinite(duration) ? duration : 0,
          at: Date.now(),
        };
      }
      savePositions(positionsRef.current);
    },
    [],
  );

  const releaseCurrentMedia = useCallback(() => {
    const el = mediaRef.current;
    if (!el) return;
    const time = el.currentTime;
    const total = el.duration;
    lastPlaybackRef.current = { time, duration: total };
    persistPosition(mediaKeyRef.current, time, total);
    mediaRef.current = null;
    releaseMediaElement(el);
  }, [persistPosition]);

  const applyFullscreen = useCallback(
    (active: boolean) => {
      const previous = fullscreenRef.current;
      fullscreenRef.current = active;
      setFullscreen(active);
      const rollback = () => {
        if (fullscreenRef.current !== active) return;
        fullscreenRef.current = previous;
        setFullscreen(previous);
      };
      if (active && typeof document !== "undefined" && document.pictureInPictureElement) {
        void document.exitPictureInPicture().catch(() => undefined);
      }
      if (isTauri) {
        void api.setPlayerFullscreen(active).catch((error) => {
          if (fullscreenRef.current !== active) return;
          fullscreenRef.current = previous;
          setFullscreen(previous);
          notify("error", errorMessage(t, error));
        });
      } else if (typeof document !== "undefined") {
        if (active) {
          if (!document.fullscreenElement) {
            const request = document.documentElement.requestFullscreen;
            if (typeof request === "function") {
              try {
                void Promise.resolve(
                  request.call(document.documentElement),
                ).catch(rollback);
              } catch {
                rollback();
              }
            } else {
              rollback();
            }
          }
        } else if (document.fullscreenElement) {
          const exit = document.exitFullscreen;
          if (typeof exit === "function") {
            try {
              void Promise.resolve(exit.call(document)).catch(rollback);
            } catch {
              rollback();
            }
          } else {
            rollback();
          }
        }
      }
    },
    [notify, t],
  );

  const closePlayer = useCallback(() => {
    releaseCurrentMedia();
    if (fullscreenRef.current) {
      applyFullscreen(false);
    } else if (typeof document !== "undefined" && document.fullscreenElement) {
      void document.exitFullscreen().catch(() => undefined);
    }
    onClose();
  }, [applyFullscreen, onClose, releaseCurrentMedia]);

  // A new file starts from a clean slate even if the modal is reused.
  const previousUrlRef = useRef(media.url);
  useEffect(() => {
    if (previousUrlRef.current === media.url) return;
    previousUrlRef.current = media.url;
    restoredRef.current = false;
    lastPersistRef.current = 0;
    if (fullscreenRef.current) applyFullscreen(false);
    setRestoredFrom(0);
    setErrored(false);
    setLoading(true);
    setPlaying(false);
    setCurrentTime(0);
    setDuration(0);
    setBuffered(0);
    lastPlaybackRef.current = { time: 0, duration: 0 };
  }, [applyFullscreen, media.url]);

  // Persist the current position when the modal closes, the page is hidden or
  // the app is closed. Position writes are throttled in onTimeUpdate.
  useEffect(() => {
    const flush = () => {
      const el = mediaRef.current;
      const time = el ? el.currentTime : lastPlaybackRef.current.time;
      const duration = el ? el.duration : lastPlaybackRef.current.duration;
      persistPosition(mediaKeyRef.current, time, duration);
    };
    const onVisibility = () => {
      if (document.hidden) flush();
    };
    window.addEventListener("pagehide", flush);
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      window.removeEventListener("pagehide", flush);
      document.removeEventListener("visibilitychange", onVisibility);
      flush();
    };
  }, [persistPosition]);

  // The decoder and buffered stream must be released explicitly: unmounting
  // the node alone can keep them alive until garbage collection. React
  // StrictMode replays cleanups while the node is still connected, so only
  // detached elements are released here; closing the modal releases the live
  // element synchronously before the parent removes it.
  useEffect(() => {
    const el = mediaRef.current;
    if (!el) return;
    return () => {
      if (!el.isConnected) releaseMediaElement(el);
    };
  }, [media.url, media.isAudio, errored]);

  // Sidecar subtitle tracks become WebVTT blob URLs bound to the video element.
  useEffect(() => {
    const tracks = media.isAudio ? [] : (media.subtitles ?? []);
    if (tracks.length === 0) {
      setSubtitleTracks([]);
      setActiveSubtitle(-1);
      return;
    }
    const created = tracks.map((track, index) => ({
      label: track.label || `Subtitle ${index + 1}`,
      language: track.language || "und",
      url: URL.createObjectURL(new Blob([track.vtt], { type: "text/vtt" })),
    }));
    setSubtitleTracks(created);
    setActiveSubtitle(0);
    return () => {
      for (const track of created) URL.revokeObjectURL(track.url);
    };
  }, [media.url, media.isAudio, media.subtitles]);

  // Keep the HTML5 text track modes in sync with the captions selector.
  useEffect(() => {
    const el = mediaRef.current;
    if (!(el instanceof HTMLVideoElement)) return;
    const tracks = el.textTracks;
    for (let index = 0; index < tracks.length; index += 1) {
      tracks[index].mode = index === activeSubtitle ? "showing" : "disabled";
    }
  }, [subtitleTracks, activeSubtitle, media.url, errored]);

  useEffect(() => {
    const onVisibility = () => setDocumentVisible(!document.hidden);
    document.addEventListener("visibilitychange", onVisibility);
    return () => document.removeEventListener("visibilitychange", onVisibility);
  }, []);

  // Lock page scrolling and move focus into the full-screen player. Restore
  // both when the player closes.
  useEffect(() => {
    if (typeof document === "undefined") return;
    const previousFocus =
      document.activeElement instanceof HTMLElement ? document.activeElement : null;
    const previousOverflow = document.body.style.overflow;
    document.body.style.overflow = "hidden";
    shellRef.current?.focus({ preventScroll: true });
    return () => {
      document.body.style.overflow = previousOverflow;
      if (previousFocus && previousFocus.isConnected) {
        previousFocus.focus({ preventScroll: true });
      }
    };
  }, []);

  // Apply playback settings to whichever media element is mounted.
  useEffect(() => {
    const el = mediaRef.current;
    if (!el) return;
    el.playbackRate = Number(speed);
    el.loop = loop;
    el.volume = volume;
    el.muted = muted;
  }, [speed, loop, volume, muted, media.url, errored]);

  useEffect(() => {
    try {
      window.localStorage.setItem(
        PREFS_KEY,
        JSON.stringify({ volume, muted, speed, loop }),
      );
    } catch {
      // Storage can be unavailable; preferences simply do not persist.
    }
  }, [volume, muted, speed, loop]);

  const togglePlay = useCallback(() => {
    const el = mediaRef.current;
    if (!el) return;
    if (el.paused || el.ended) void el.play().catch(() => undefined);
    else el.pause();
  }, []);

  const seekBy = useCallback((delta: number) => {
    const el = mediaRef.current;
    if (!el) return;
    const upper =
      Number.isFinite(el.duration) && el.duration > 0
        ? el.duration
        : Math.max(el.currentTime + delta, 0);
    const next = Math.min(Math.max(0, el.currentTime + delta), upper);
    el.currentTime = next;
    setCurrentTime(next);
  }, []);

  const seekToFraction = useCallback((fraction: number) => {
    const el = mediaRef.current;
    if (!el) return;
    const total = Number.isFinite(el.duration) && el.duration > 0 ? el.duration : 0;
    if (!total) return;
    const next = Math.min(total, Math.max(0, total * fraction));
    el.currentTime = next;
    setCurrentTime(next);
  }, []);

  const cycleSpeed = useCallback((direction: 1 | -1) => {
    setSpeed((current) => {
      const index = SPEEDS.findIndex((entry) => entry.value === current);
      const nextIndex = Math.min(
        SPEEDS.length - 1,
        Math.max(0, (index < 0 ? 1 : index) + direction),
      );
      return SPEEDS[nextIndex].value;
    });
  }, []);

  const changeVolume = useCallback((value: number) => {
    const next = Math.min(1, Math.max(0, value));
    setVolume(next);
    setMuted(next === 0);
  }, []);

  const toggleMute = useCallback(() => {
    if (muted || volume === 0) {
      if (volume === 0) setVolume(0.6);
      setMuted(false);
    } else {
      setMuted(true);
    }
  }, [muted, volume]);

  const toggleFullscreen = useCallback(() => {
    if (media.isAudio) return;
    applyFullscreen(!fullscreenRef.current);
  }, [applyFullscreen, media.isAudio]);

  const cycleCaptions = useCallback(() => {
    setActiveSubtitle((current) => {
      if (subtitleTracks.length === 0) return -1;
      if (current >= subtitleTracks.length - 1) return -1;
      return current + 1;
    });
  }, [subtitleTracks.length]);

  useEffect(() => {
    if (isTauri || typeof document === "undefined") return;
    const onFullscreenChange = () => {
      if (!document.fullscreenElement && fullscreenRef.current) {
        fullscreenRef.current = false;
        setFullscreen(false);
      }
    };
    document.addEventListener("fullscreenchange", onFullscreenChange);
    return () => document.removeEventListener("fullscreenchange", onFullscreenChange);
  }, []);

  useEffect(
    () => () => {
      if (!fullscreenRef.current) return;
      fullscreenRef.current = false;
      if (isTauri) {
        void api.setPlayerFullscreen(false).catch(() => undefined);
      } else if (typeof document !== "undefined" && document.fullscreenElement) {
        void document.exitFullscreen().catch(() => undefined);
      }
    },
    [],
  );

  const togglePip = useCallback(() => {
    const el = mediaRef.current;
    if (!(el instanceof HTMLVideoElement)) return;
    if (document.pictureInPictureElement) {
      void document.exitPictureInPicture();
    } else if (document.pictureInPictureEnabled) {
      if (fullscreenRef.current || document.fullscreenElement) {
        applyFullscreen(false);
      }
      void el.requestPictureInPicture().catch(() => undefined);
    }
  }, [applyFullscreen]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.defaultPrevented) return;
      if (event.key === "Tab") {
        // Keep keyboard focus inside the player screen. When a Picker menu is
        // open in its portal, let the Picker manage focus itself.
        if (document.querySelector(".picker-menu")) return;
        const shell = shellRef.current;
        if (!shell) return;
        const focusable = Array.from(
          shell.querySelectorAll<HTMLElement>(
            'button:not([disabled]), [href], input:not([disabled]), select:not([disabled]), textarea:not([disabled]), [tabindex]:not([tabindex="-1"])',
          ),
        );
        if (focusable.length === 0) {
          event.preventDefault();
          shell.focus({ preventScroll: true });
          return;
        }
        const first = focusable[0];
        const last = focusable[focusable.length - 1];
        const active = document.activeElement as HTMLElement | null;
        const inside = active !== null && shell.contains(active);
        if (event.shiftKey) {
          if (!inside || active === first) {
            event.preventDefault();
            last.focus();
          }
        } else if (!inside || active === last) {
          event.preventDefault();
          first.focus();
        }
        return;
      }
      if (event.key === "Escape") {
        if (fullscreenRef.current) {
          applyFullscreen(false);
          return;
        }
        if (document.fullscreenElement) {
          void document.exitFullscreen().catch(() => undefined);
          return;
        }
        closePlayer();
        return;
      }
      const target = event.target as HTMLElement | null;
      const tag = target?.tagName ?? "";
      const isRange = tag === "INPUT" && (target as HTMLInputElement).type === "range";
      if (
        target &&
        (target.isContentEditable ||
          tag === "TEXTAREA" ||
          tag === "SELECT" ||
          (tag === "INPUT" && !isRange))
      ) {
        return;
      }
      // A focused slider keeps its native arrow-key behaviour; other player
      // shortcuts still work. Buttons keep native Space/Enter activation for
      // keyboard users without disabling the rest after a mouse click.
      if (target && isRange && ["ArrowUp", "ArrowDown", "ArrowLeft", "ArrowRight"].includes(event.key)) {
        return;
      }
      if (tag === "BUTTON" && (event.code === "Space" || event.key === "Enter")) {
        return;
      }
      if (event.ctrlKey || event.metaKey || event.altKey) return;
      const el = mediaRef.current;
      if (!el) return;
      const key = event.key.toLowerCase();
      if (event.code === "Space") {
        event.preventDefault();
        togglePlay();
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        seekBy(event.shiftKey ? 10 : 5);
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        seekBy(event.shiftKey ? -10 : -5);
      } else if (event.key === "ArrowUp") {
        event.preventDefault();
        const next = Math.min(1, Math.round(((muted ? 0 : volume) + 0.05) * 100) / 100);
        setVolume(next);
        setMuted(next === 0);
      } else if (event.key === "ArrowDown") {
        event.preventDefault();
        const next = Math.max(0, Math.round(((muted ? 0 : volume) - 0.05) * 100) / 100);
        setVolume(next);
        setMuted(next === 0);
      } else if (key === "k") {
        event.preventDefault();
        togglePlay();
      } else if (key === "j") {
        event.preventDefault();
        seekBy(-10);
      } else if (key === "l") {
        event.preventDefault();
        seekBy(10);
      } else if (event.key === "[") {
        event.preventDefault();
        cycleSpeed(-1);
      } else if (event.key === "]") {
        event.preventDefault();
        cycleSpeed(1);
      } else if (/^[0-9]$/.test(event.key)) {
        event.preventDefault();
        seekToFraction(Number(event.key) / 10);
      } else if (key === "m") {
        toggleMute();
      } else if (key === "f") {
        toggleFullscreen();
      } else if (key === "c" && subtitleTracks.length > 0) {
        event.preventDefault();
        cycleCaptions();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [
    applyFullscreen,
    closePlayer,
    cycleCaptions,
    cycleSpeed,
    muted,
    seekBy,
    seekToFraction,
    subtitleTracks.length,
    toggleFullscreen,
    toggleMute,
    togglePlay,
    volume,
  ]);

  const openWithDefaultPlayer = async () => {
    try {
      const source = media.source;
      if (source?.kind === "queue") {
        await api.openDownloadedFile(source.id);
      } else if (source?.kind === "history") {
        await api.openHistoryFile(source.id);
      } else {
        await api.openExternalPath(media.filePath);
      }
    } catch (error) {
      notify("error", errorMessage(t, error));
    }
  };

  const revealControls = useCallback(() => {
    setControlsVisible(true);
    if (hideControlsTimerRef.current !== null) {
      window.clearTimeout(hideControlsTimerRef.current);
      hideControlsTimerRef.current = null;
    }
  }, []);

  const scheduleHideControls = useCallback(() => {
    if (hideControlsTimerRef.current !== null) {
      window.clearTimeout(hideControlsTimerRef.current);
    }
    hideControlsTimerRef.current = window.setTimeout(() => {
      hideControlsTimerRef.current = null;
      setControlsVisible(false);
    }, 2500);
  }, []);

  useEffect(() => {
    const shouldAutoHide = playing && !errored && !loading;
    if (!shouldAutoHide) {
      revealControls();
      return;
    }
    scheduleHideControls();
    const show = () => {
      revealControls();
      scheduleHideControls();
    };
    window.addEventListener("pointermove", show);
    window.addEventListener("keydown", show);
    window.addEventListener("touchstart", show, { passive: true });
    return () => {
      window.removeEventListener("pointermove", show);
      window.removeEventListener("keydown", show);
      window.removeEventListener("touchstart", show);
      if (hideControlsTimerRef.current !== null) {
        window.clearTimeout(hideControlsTimerRef.current);
        hideControlsTimerRef.current = null;
      }
    };
  }, [playing, errored, loading, revealControls, scheduleHideControls]);

  const handleLoadedMetadata = (event: SyntheticEvent<HTMLMediaElement>) => {
    const el = event.currentTarget;
    const nextDuration = Number.isFinite(el.duration) ? el.duration : 0;
    setDuration(nextDuration);
    setLoading(false);
    setBuffered(bufferedEndFor(el.buffered, el.currentTime || 0));
    if (restoredRef.current) return;
    restoredRef.current = true;
    const saved = positionsRef.current[mediaKey];
    if (
      saved &&
      saved.t > 5 &&
      (nextDuration <= 0 || saved.t < nextDuration - 5)
    ) {
      const target = Math.min(saved.t, nextDuration > 0 ? nextDuration : saved.t);
      el.currentTime = target;
      lastPlaybackRef.current = { time: target, duration: nextDuration };
      setCurrentTime(target);
      setRestoredFrom(target);
      notify("info", t("playerResumed", { time: formatTime(target) }));
    }
  };

  const handleProgress = (event: SyntheticEvent<HTMLMediaElement>) => {
    const el = event.currentTarget;
    setBuffered(bufferedEndFor(el.buffered, el.currentTime || 0));
  };

  const handleMediaError = () => {
    setLoading(false);
    setPlaying(false);
    setErrored(true);
  };

  const mediaEvents = {
    onPlay: () => setPlaying(true),
    onPlaying: () => {
      setLoading(false);
      setPlaying(true);
    },
    onPause: (event: SyntheticEvent<HTMLMediaElement>) => {
      setPlaying(false);
      const el = event.currentTarget;
      lastPlaybackRef.current = { time: el.currentTime, duration: el.duration };
      persistPosition(mediaKey, el.currentTime, el.duration);
    },
    onWaiting: (event: SyntheticEvent<HTMLMediaElement>) => {
      // Seeking while paused can fire `waiting`; only show the buffering
      // spinner when playback actually needs more data.
      if (!event.currentTarget.paused) setLoading(true);
    },
    onCanPlay: () => setLoading(false),
    onLoadedMetadata: handleLoadedMetadata,
    onDurationChange: handleLoadedMetadata,
    onTimeUpdate: (event: SyntheticEvent<HTMLMediaElement>) => {
      const el = event.currentTarget;
      lastPlaybackRef.current = { time: el.currentTime, duration: el.duration };
      setCurrentTime(el.currentTime);
      setBuffered(bufferedEndFor(el.buffered, el.currentTime || 0));
      const now = Date.now();
      if (el.paused || now - lastPersistRef.current < 5000) return;
      lastPersistRef.current = now;
      persistPosition(mediaKey, el.currentTime, el.duration);
    },
    onSeeked: (event: SyntheticEvent<HTMLMediaElement>) => {
      const el = event.currentTarget;
      lastPlaybackRef.current = { time: el.currentTime, duration: el.duration };
      setBuffered(bufferedEndFor(el.buffered, el.currentTime || 0));
      persistPosition(mediaKey, el.currentTime, el.duration);
    },
    onProgress: handleProgress,
    onEnded: () => {
      setPlaying(false);
      lastPlaybackRef.current = { time: 0, duration: 0 };
      persistPosition(mediaKey, 0, 0, true);
      setRestoredFrom(0);
    },
    onError: handleMediaError,
  };

  const safeDuration = duration > 0 && Number.isFinite(duration) ? duration : 0;
  const progressPct = safeDuration
    ? Math.min(100, (currentTime / safeDuration) * 100)
    : 0;
  const bufferedPct = safeDuration
    ? Math.min(100, (buffered / safeDuration) * 100)
    : 0;
  const volumePct = Math.round((muted ? 0 : volume) * 100);
  const fileName = baseName(media.filePath);
  const heading = media.title || fileName || t("playerTitle");

  const transportControls = (
              <div className="player-controls">
                <div className="player-seek">
                  <span className="player-time player-time-current mono" dir="ltr">
                    {formatTime(currentTime)}
                  </span>
                  <input
                    type="range"
                    className="player-range"
                    dir="ltr"
                    min={0}
                    max={safeDuration || 1}
                    step={0.1}
                    value={safeDuration ? Math.min(currentTime, safeDuration) : 0}
                    disabled={!safeDuration}
                    aria-label={t("playerSeek")}
                    onChange={(event) => {
                      const next = Number(event.target.value);
                      setCurrentTime(next);
                      const el = mediaRef.current;
                      if (el) el.currentTime = next;
                    }}
                    style={
                      {
                        "--progress": `${progressPct}%`,
                        "--buffered": `${bufferedPct}%`,
                      } as CSSProperties
                    }
                  />
                  <span className="player-time mono" dir="ltr">
                    {formatTime(safeDuration)}
                  </span>
                </div>
                <div className="player-transport">
                  <div className="player-transport-side">
                    <button
                      type="button"
                      className={loop ? "player-toggle on" : "player-toggle"}
                      onClick={() => setLoop((value) => !value)}
                      aria-pressed={loop}
                      aria-label={t("playerLoop")}
                      title={t("playerLoop")}
                    >
                      <PlayerIcon name="repeat" size={17} />
                    </button>
                  </div>
                  <div className="player-transport-main">
                    <button
                      type="button"
                      className="player-skip"
                      onClick={() => seekBy(-10)}
                      aria-label={t("playerBack10")}
                      title={t("playerBack10")}
                    >
                      <PlayerIcon name="back10" size={20} />
                    </button>
                    <button
                      type="button"
                      className="player-play"
                      onClick={togglePlay}
                      aria-label={playing ? t("playerPause") : t("playerPlay")}
                      title={playing ? t("playerPause") : t("playerPlay")}
                    >
                      <PlayerIcon name={playing ? "pause" : "play"} size={22} />
                    </button>
                    <button
                      type="button"
                      className="player-skip"
                      onClick={() => seekBy(10)}
                      aria-label={t("playerForward10")}
                      title={t("playerForward10")}
                    >
                      <PlayerIcon name="forward10" size={20} />
                    </button>
                  </div>
                  <div className="player-transport-side player-volume">
                    <button
                      type="button"
                      className="player-toggle"
                      onClick={toggleMute}
                      aria-label={
                        muted || volume === 0 ? t("playerUnmute") : t("playerMute")
                      }
                      title={muted || volume === 0 ? t("playerUnmute") : t("playerMute")}
                    >
                      <PlayerIcon
                        name={muted || volume === 0 ? "mute" : "volume"}
                        size={18}
                      />
                    </button>
                    <input
                      type="range"
                      className="player-range player-volume-range"
                      dir="ltr"
                      min={0}
                      max={1}
                      step={0.01}
                      value={muted ? 0 : volume}
                      aria-label={t("playerVolume")}
                      onChange={(event) => changeVolume(Number(event.target.value))}
                      style={
                        {
                          "--progress": `${volumePct}%`,
                          "--buffered": "0%",
                        } as CSSProperties
                      }
                    />
                  </div>
                </div>
              </div>
  );

  const content = (
    <div
      className="modal-backdrop player-screen-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={heading}
      onClick={(event) => {
        if (event.target === event.currentTarget) closePlayer();
      }}
    >
      <div
        className={[
          "modal player-modal player-screen",
          fullscreen ? "is-fullscreen" : "",
          controlsVisible ? "controls-visible" : "controls-hidden",
        ]
          .filter(Boolean)
          .join(" ")}
        ref={shellRef}
        tabIndex={-1}
        onPointerUp={(event) => {
          // A mouse click would leave the control focused, so the next Space
          // would press that button again instead of toggling playback.
          // Keyboard activation does not fire pointerup and keeps its focus.
          const target = event.target as Element | null;
          target?.closest("button")?.blur();
        }}
      >
        <header className="player-head">
          <div className="player-heading">
            <span className="player-type-icon" aria-hidden="true">
              <PlayerIcon name={media.isAudio ? "audio" : "video"} size={20} />
            </span>
            <div className="player-meta">
              <h2 className="player-title" dir="auto" title={heading}>
                {heading}
              </h2>
              <div className="player-sub">
                <span className="player-chip">
                  {media.isAudio ? t("playerAudio") : t("playerVideo")}
                </span>
                {media.transcoded && (
                  <span className="engine-badge">{t("playerRemuxed")}</span>
                )}
                {restoredFrom > 0 && (
                  <span
                    className="player-chip"
                    title={t("playerResumed", { time: formatTime(restoredFrom) })}
                  >
                    {t("playerResumed", { time: formatTime(restoredFrom) })}
                  </span>
                )}
                {fileName && (
                  <span className="player-file mono" dir="auto" title={media.filePath}>
                    {fileName}
                  </span>
                )}
              </div>
            </div>
          </div>
          <div className="player-head-actions">
            {canPip && (
              <button
                type="button"
                className="icon-button"
                onClick={togglePip}
                aria-label={t("playerPip")}
                title={t("playerPip")}
              >
                <PlayerIcon name="pip" size={17} />
              </button>
            )}
            {!media.isAudio && (
              <button
                type="button"
                className="icon-button"
                onClick={toggleFullscreen}
                aria-label={t("playerFullscreen")}
                aria-pressed={fullscreen}
                title={t("playerFullscreen")}
              >
                <PlayerIcon name="fullscreen" size={17} />
              </button>
            )}
            {!media.isAudio && subtitleTracks.length > 0 && (
              <button
                type="button"
                className={
                  activeSubtitle >= 0
                    ? "icon-button player-captions on"
                    : "icon-button player-captions"
                }
                onClick={cycleCaptions}
                aria-label={t("playerCaptions")}
                aria-pressed={activeSubtitle >= 0}
                title={
                  activeSubtitle >= 0
                    ? `${t("playerCaptions")}: ${subtitleTracks[activeSubtitle]?.label ?? ""}`
                    : t("playerCaptionsOff")
                }
              >
                CC
              </button>
            )}
            <Picker
              value={speed}
              options={SPEEDS}
              onChange={setSpeed}
              ariaLabel={t("playerSpeed")}
              align="end"
            />
            <button
              type="button"
              className="btn ghost small"
              onClick={() => void openWithDefaultPlayer()}
              title={t("openWithDefaultPlayer")}
            >
              {t("openWithDefaultPlayer")}
            </button>
            <button
              type="button"
              className="icon-button"
              onClick={closePlayer}
              aria-label={t("close")}
              title={t("close")}
            >
              <PlayerIcon name="close" size={17} />
            </button>
          </div>
        </header>

        <div className="player-stage">
          {errored ? (
            <div className="player-fallback">
              <p>{t("cannotPlayInApp")}</p>
              <p className="player-fallback-sub">{t("cannotPlay")}</p>
              <button
                type="button"
                className="btn primary"
                onClick={() => void openWithDefaultPlayer()}
              >
                {t("openWithDefaultPlayer")}
              </button>
            </div>
          ) : media.isAudio ? (
            <div className="audio-stage">
              <div
                className={
                  playing && documentVisible ? "audio-art playing" : "audio-art"
                }
                aria-hidden="true"
              >
                {coverSource ? (
                  <img
                    className="audio-cover"
                    src={coverSource}
                    alt=""
                    decoding="async"
                  />
                ) : (
                  <PlayerIcon name="audio" size={48} />
                )}
              </div>
              <div className="audio-caption">
                <strong className="audio-title" dir="auto" title={heading}>
                  {heading}
                </strong>
                <span className="audio-file mono" dir="auto" title={media.filePath}>
                  {fileName}
                </span>
              </div>
              <audio
                key={media.url}
                ref={(node) => {
                  mediaRef.current = node;
                }}
                src={media.url}
                autoPlay
                preload="metadata"
                className="player-media-hidden"
                {...mediaEvents}
              />
              {transportControls}
            </div>
          ) : (
            <div className="video-frame">
              <video
                key={media.url}
                ref={(node) => {
                  mediaRef.current = node;
                }}
                src={media.url}
                poster={coverSource || undefined}
                autoPlay
                playsInline
                preload="metadata"
                className="video-element"
                onClick={() => {
                  revealControls();
                  togglePlay();
                }}
                onDoubleClick={() => {
                  revealControls();
                  toggleFullscreen();
                }}
                {...mediaEvents}
              >
                {subtitleTracks.map((track, index) => (
                  <track
                    key={track.url}
                    kind="subtitles"
                    src={track.url}
                    label={track.label}
                    srcLang={track.language}
                    default={index === 0}
                  />
                ))}
              </video>
              {!playing && !loading && !errored && (
                <button
                  type="button"
                  className="player-center-play"
                  onClick={(event) => {
                    event.stopPropagation();
                    revealControls();
                    togglePlay();
                  }}
                  aria-label={t("playerPlay")}
                  title={t("playerPlay")}
                >
                  <PlayerIcon name="play" size={40} />
                </button>
              )}
            </div>
          )}
          {!errored && loading && (
            <div className="player-loading" role="status">
              <span className="player-spinner" aria-hidden="true" />
              <span>{t("playerLoading")}</span>
            </div>
          )}
        </div>

        {!errored && !media.isAudio && (
          <div className="video-controls">{transportControls}</div>
        )}

        {!errored && (
          <div className="player-hint" role="note">
            {splitPlayerHints(t("playerKeysHint"), media.isAudio).map((part) => (
              <span className="player-hint-item" key={part}>
                {part}
              </span>
            ))}
          </div>
        )}
      </div>
    </div>
  );

  if (typeof document === "undefined") return content;
  return createPortal(content, document.body);
}
