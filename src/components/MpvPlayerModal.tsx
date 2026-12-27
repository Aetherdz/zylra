import { useMemo, useRef, type CSSProperties, type ReactElement } from "react";
import { api, thumbnailSource } from "../api";
import { errorMessage } from "../errors";
import type { TFunction } from "../i18n";
import { PLAYER_SPEEDS } from "../mpvPlayer";
import { baseName, formatTime } from "../playerStorage";
import type { MediaSourceRef, MediaStreamInfo } from "../types";
import { useMpvPlayer } from "../useMpvPlayer";
import "../mpvPlayer.css";
import { Picker } from "./Picker";

type MpvIconName =
  | "play"
  | "pause"
  | "back10"
  | "forward10"
  | "volume"
  | "mute"
  | "repeat"
  | "fullscreen"
  | "audio"
  | "video"
  | "close"
  | "check";

function MpvIcon({ name, size = 18 }: { name: MpvIconName; size?: number }) {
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
    case "check":
      return (
        <svg width={size} height={size} viewBox="0 0 24 24" fill="none" aria-hidden="true">
          <path
            d="m5.5 12.5 4.3 4.3L18.5 8"
            stroke="currentColor"
            strokeWidth="2.1"
            strokeLinecap="round"
            strokeLinejoin="round"
          />
        </svg>
      );
  }
}

export function MpvPlayerModal({
  t,
  media,
  onClose,
  notify,
  onRequestHtml5,
}: {
  t: TFunction;
  media: MediaStreamInfo;
  onClose: () => void;
  notify: (kind: "info" | "error" | "success", text: string) => void;
  onRequestHtml5: (source: MediaSourceRef) => void;
}): ReactElement {
  const controls = useMpvPlayer({ media, t, notify, onClose });
  const { state } = controls;
  const pendingSeekRef = useRef<number | null>(null);
  const coverSource = useMemo(
    () => thumbnailSource(media.thumbnail),
    [media.thumbnail],
  );

  const fileName = baseName(media.filePath);
  const heading = media.title || fileName || t("playerTitle");
  const mediaSource = media.source;
  const restoredLabel =
    state.restoredFrom > 0
      ? t("playerResumed", { time: formatTime(state.restoredFrom) })
      : "";

  const speedOptions = useMemo(() => {
    const preset = PLAYER_SPEEDS.some((option) => option.value === state.speed);
    return preset
      ? [...PLAYER_SPEEDS]
      : [
          ...PLAYER_SPEEDS,
          { value: state.speed, label: `${Number(state.speed)}x` },
        ];
  }, [state.speed]);

  const isStarting = state.phase === "starting";
  const isPlaying = state.phase === "playing";
  const isPaused = state.phase === "paused";
  const isMuted = state.muted || state.volume <= 0;
  const safeDuration =
    Number.isFinite(state.duration) && state.duration > 0 ? state.duration : 0;
  const rawPosition = Number.isFinite(controls.position) ? controls.position : 0;
  const seekValue = safeDuration
    ? Math.min(Math.max(0, rawPosition), safeDuration)
    : 0;
  const progressPct = safeDuration
    ? Math.min(100, Math.max(0, (rawPosition / safeDuration) * 100))
    : 0;
  const volumeLevel = state.muted ? 0 : Math.min(1, Math.max(0, state.volume));
  const volumePct = Math.round(volumeLevel * 100);
  const showFullscreen =
    !media.isAudio &&
    ((state.hasWindow && controls.canFullscreen) || state.fullscreen);

  const statusText = isStarting
    ? t("playerMpvStarting")
    : isPaused
      ? t("playerMpvWindowPaused")
      : t("playerMpvWindowPlaying");
  const statusPlaying = isPlaying && !state.buffering;

  const openExternal = async () => {
    try {
      await api.openExternalPath(media.filePath);
    } catch (error) {
      notify("error", errorMessage(t, error));
    }
  };

  const commitPendingSeek = () => {
    const pending = pendingSeekRef.current;
    if (pending === null) return;
    pendingSeekRef.current = null;
    controls.commitSeek(pending);
  };

  const renderControls = () => (
    <div className="player-controls">
      <div className="player-seek">
        <span
          className="player-time player-time-current mono"
          dir="ltr"
        >
          {formatTime(rawPosition)}
        </span>
        <input
          type="range"
          className="player-range"
          dir="ltr"
          min={0}
          max={safeDuration || 1}
          step={0.1}
          value={seekValue}
          disabled={!controls.canSeek}
          aria-label={t("playerSeek")}
          onChange={(event) => {
            const next = Number(event.target.value);
            pendingSeekRef.current = next;
            controls.previewSeek(next);
          }}
          onPointerUp={commitPendingSeek}
          onPointerCancel={commitPendingSeek}
          onMouseUp={commitPendingSeek}
          onTouchEnd={commitPendingSeek}
          onKeyUp={commitPendingSeek}
          onBlur={commitPendingSeek}
          style={
            {
              "--progress": `${progressPct}%`,
              "--buffered": "0%",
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
            className={state.loop ? "player-toggle on" : "player-toggle"}
            onClick={controls.toggleLoop}
            aria-pressed={state.loop}
            aria-label={t("playerLoop")}
            title={t("playerLoop")}
            disabled={isStarting}
          >
            <MpvIcon name="repeat" size={17} />
          </button>
        </div>
        <div className="player-transport-main">
          <button
            type="button"
            className="player-skip"
            onClick={() => controls.seekBy(-10)}
            aria-label={t("playerBack10")}
            title={t("playerBack10")}
            disabled={isStarting}
          >
            <MpvIcon name="back10" size={20} />
          </button>
          <button
            type="button"
            className="player-play"
            onClick={controls.togglePlay}
            aria-label={isPlaying ? t("playerPause") : t("playerPlay")}
            title={isPlaying ? t("playerPause") : t("playerPlay")}
            disabled={isStarting}
          >
            <MpvIcon name={isPlaying ? "pause" : "play"} size={22} />
          </button>
          <button
            type="button"
            className="player-skip"
            onClick={() => controls.seekBy(10)}
            aria-label={t("playerForward10")}
            title={t("playerForward10")}
            disabled={isStarting}
          >
            <MpvIcon name="forward10" size={20} />
          </button>
        </div>
        <div className="player-transport-side player-volume">
          <button
            type="button"
            className="player-toggle"
            onClick={controls.toggleMute}
            aria-label={isMuted ? t("playerUnmute") : t("playerMute")}
            title={isMuted ? t("playerUnmute") : t("playerMute")}
            disabled={isStarting}
          >
            <MpvIcon name={isMuted ? "mute" : "volume"} size={18} />
          </button>
          <input
            type="range"
            className="player-range player-volume-range"
            dir="ltr"
            min={0}
            max={1}
            step={0.01}
            value={volumeLevel}
            aria-label={t("playerVolume")}
            onChange={(event) => controls.setVolume(Number(event.target.value))}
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

  return (
    <div
      className="modal-backdrop"
      role="dialog"
      aria-modal="true"
      aria-label={heading}
      onClick={(event) => {
        if (event.target === event.currentTarget) controls.close();
      }}
    >
      <div
        className="modal player-modal mpv-modal"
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
              <MpvIcon name={media.isAudio ? "audio" : "video"} size={20} />
            </span>
            <div className="player-meta">
              <h2 className="player-title" dir="auto" title={heading}>
                {heading}
              </h2>
              <div className="player-sub">
                <span className="player-chip">
                  {media.isAudio ? t("playerAudio") : t("playerVideo")}
                </span>
                <span className="engine-badge">{t("playerMpv")}</span>
                {restoredLabel && (
                  <span className="player-chip" title={restoredLabel}>
                    {restoredLabel}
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
            {showFullscreen && (
              <button
                type="button"
                className="icon-button"
                onClick={controls.toggleFullscreen}
                aria-pressed={state.fullscreen}
                aria-label={t("playerFullscreen")}
                title={t("playerFullscreen")}
              >
                <MpvIcon name="fullscreen" size={17} />
              </button>
            )}
            <Picker
              value={state.speed}
              options={speedOptions}
              onChange={controls.setSpeed}
              ariaLabel={t("playerSpeed")}
              align="end"
            />
            <button
              type="button"
              className="btn ghost small"
              onClick={() => void openExternal()}
            >
              {t("openExternal")}
            </button>
            <button
              type="button"
              className="icon-button"
              onClick={controls.close}
              aria-label={t("close")}
              title={t("close")}
            >
              <MpvIcon name="close" size={17} />
            </button>
          </div>
        </header>

        <div className="player-stage">
          {state.phase === "error" ? (
            <div className="player-fallback">
              <p>{errorMessage(t, state.error, t("playerMpvFailed"))}</p>
              <div className="mpv-fallback-actions">
                {mediaSource && (
                  <button
                    type="button"
                    className="btn primary small"
                    onClick={() => {
                      controls.close();
                      onRequestHtml5(mediaSource);
                    }}
                  >
                    {t("playerMpvFallback")}
                  </button>
                )}
                <button
                  type="button"
                  className="btn ghost small"
                  onClick={() => void openExternal()}
                >
                  {t("openExternal")}
                </button>
              </div>
            </div>
          ) : state.phase === "ended" ? (
            <div className="mpv-state-panel">
              <span className="mpv-state-icon" aria-hidden="true">
                <MpvIcon name="check" size={26} />
              </span>
              <h3 className="mpv-state-title">{t("playerFinished")}</h3>
              <button
                type="button"
                className="btn primary"
                onClick={controls.replay}
              >
                <MpvIcon name="repeat" size={16} />
                {t("playerReplay")}
              </button>
            </div>
          ) : media.isAudio ? (
            <div className="audio-stage">
              <div
                className={statusPlaying ? "audio-art playing" : "audio-art"}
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
                  <MpvIcon name="audio" size={48} />
                )}
              </div>
              <div className="audio-caption">
                <strong className="audio-title" dir="auto" title={heading}>
                  {heading}
                </strong>
                {fileName && (
                  <span className="audio-file mono" dir="auto" title={media.filePath}>
                    {fileName}
                  </span>
                )}
              </div>
              {renderControls()}
            </div>
          ) : (
            <div className="mpv-video-stage">
              <div className="mpv-poster">
                {coverSource ? (
                  <img src={coverSource} alt="" decoding="async" />
                ) : (
                  <MpvIcon name="video" size={38} />
                )}
              </div>
              <div
                className={statusPlaying ? "mpv-status playing" : "mpv-status"}
                aria-live="polite"
              >
                <span className="mpv-status-dot" aria-hidden="true" />
                <span>{statusText}</span>
              </div>
              {state.hasWindow && !isStarting && (
                <button
                  type="button"
                  className="btn ghost small"
                  onClick={controls.showWindow}
                >
                  {t("playerMpvShowWindow")}
                </button>
              )}
              {renderControls()}
            </div>
          )}
          {state.phase === "starting" && (
            <div className="player-loading" role="status">
              <span className="player-spinner" aria-hidden="true" />
              <span>{t("playerMpvStarting")}</span>
            </div>
          )}
          {isPlaying && state.buffering && (
            <div className="player-loading" role="status">
              <span className="player-spinner" aria-hidden="true" />
              <span>{t("playerLoading")}</span>
            </div>
          )}
        </div>

        <div className="player-hint" role="note">
          {t("playerKeysHint")
            .split("·")
            .map((part) => part.trim())
            .filter(Boolean)
            .map((part) => (
              <span className="player-hint-item" key={part}>
                {part}
              </span>
            ))}
        </div>
      </div>
    </div>
  );
}
