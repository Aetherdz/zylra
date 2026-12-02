import { useEffect, useRef, useState } from "react";
import { api } from "../api";
import type { TFunction } from "../i18n";
import type { MediaStreamInfo } from "../types";
import { Picker } from "./Picker";

const SPEEDS = [
  { value: "0.75", label: "0.75x" },
  { value: "1", label: "1.0x" },
  { value: "1.25", label: "1.25x" },
  { value: "1.5", label: "1.5x" },
  { value: "2", label: "2.0x" },
];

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
  const [speed, setSpeed] = useState("1");
  const [errored, setErrored] = useState(false);

  useEffect(() => {
    const el = mediaRef.current;
    if (el) {
      el.playbackRate = Number(speed);
    }
  }, [speed]);

  useEffect(() => {
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        onClose();
        return;
      }
      const target = event.target as HTMLElement | null;
      if (target && ["INPUT", "TEXTAREA", "SELECT", "BUTTON"].includes(target.tagName)) {
        return;
      }
      const el = mediaRef.current;
      if (!el) return;
      if (event.code === "Space") {
        event.preventDefault();
        if (el.paused) void el.play();
        else el.pause();
      } else if (event.key === "ArrowRight") {
        event.preventDefault();
        el.currentTime = Math.min(el.duration || el.currentTime + 5, el.currentTime + 5);
      } else if (event.key === "ArrowLeft") {
        event.preventDefault();
        el.currentTime = Math.max(0, el.currentTime - 5);
      } else if (event.key.toLowerCase() === "m") {
        el.muted = !el.muted;
      } else if (event.key.toLowerCase() === "f" && !media.isAudio && el instanceof HTMLVideoElement) {
        if (document.fullscreenElement) {
          void document.exitFullscreen();
        } else {
          void el.requestFullscreen();
        }
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [media.isAudio, onClose]);

  const openExternal = async () => {
    try {
      await api.openExternalPath(media.filePath);
    } catch (error) {
      notify("error", String(error));
    }
  };

  return (
    <div className="modal-backdrop" role="dialog" aria-modal="true" aria-label={media.title || t("playerTitle")} onClick={onClose}>
      <div className="modal player-modal" onClick={(event) => event.stopPropagation()}>
        <header className="modal-header">
          <div className="player-heading">
            <h2>{media.title || t("playerTitle")}</h2>
            {media.transcoded && <span className="engine-badge">{t("playerRemuxed")}</span>}
          </div>
          <div className="player-head-actions">
            <Picker
              value={speed}
              options={SPEEDS}
              onChange={setSpeed}
              ariaLabel={t("playerSpeed")}
              align="end"
            />
            <button type="button" className="btn ghost small" onClick={() => void openExternal()}>
              {t("openExternal")}
            </button>
            <button type="button" className="icon-button" onClick={onClose} aria-label={t("close")}>
              ×
            </button>
          </div>
        </header>

        <div className="player-stage">
          {errored ? (
            <div className="player-fallback">
              <p>{t("cannotPlay")}</p>
              <button type="button" className="btn primary small" onClick={() => void openExternal()}>
                {t("openExternal")}
              </button>
            </div>
          ) : media.isAudio ? (
            <div className="audio-stage">
              <div className="audio-badge mono">AUDIO</div>
              <strong className="audio-title">{media.title}</strong>
              <span className="path-chip" title={media.filePath}>{media.filePath}</span>
              <audio
                ref={(node) => {
                  mediaRef.current = node;
                }}
                src={media.url}
                controls
                autoPlay
                className="audio-element"
                onError={() => setErrored(true)}
              />
            </div>
          ) : (
            <video
              ref={(node) => {
                mediaRef.current = node;
              }}
              src={media.url}
              controls
              autoPlay
              playsInline
              className="video-element"
              onError={() => setErrored(true)}
            />
          )}
        </div>
      </div>
    </div>
  );
}
