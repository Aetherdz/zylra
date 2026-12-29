import { memo, useEffect, useId, useMemo } from "react";
import { smoothPath } from "../../curve";
import { bumpDevCounter } from "../../devProbe";
import { errorDetail, errorFromParts } from "../../errors";
import { formatBytes, formatPercentOf, formatSpeed } from "../../format";
import type { TFunction } from "../../i18n";
import { useLive, useSparkline, useTotals } from "../../live";
import type { ArchiveJob, DownloadItem } from "../../types";
import { Icon } from "../../App";
import { Thumb } from "../Thumb";
import { PlatformMark, platformOf } from "../PlatformMark";
import {
  PLAYABLE_RE,
  archiveStateLabel,
  categoryClass,
  checksumAlgorithmLabel,
  hostOf,
  thumbLabel,
} from "./helpers";

function Sparkline({ values }: { values: number[] }) {
  const gradientId = useId();
  const { line, area } = useMemo(() => {
    const series = values.length ? values : [0];
    const max = Math.max(...series, 1);
    const width = 144;
    if (series.length === 1) {
      const flat = `M 0 56 L ${width} 56`;
      return { line: flat, area: `${flat} L ${width} 66 L 0 66 Z` };
    }
    const coords = series.map((value, index): [number, number] => {
      const x = (index / (series.length - 1)) * width;
      const y = 56 - (Math.max(0, value) / max) * 52;
      return [x, y];
    });
    const path = smoothPath(coords);
    const baseline = 66;
    return {
      line: path,
      area: `${path} L ${width} ${baseline} L 0 ${baseline} Z`,
    };
  }, [values]);

  return (
    <svg
      className="sparkline"
      viewBox="0 0 144 80"
      preserveAspectRatio="none"
      aria-hidden="true"
    >
      <defs>
        <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="currentColor" stopOpacity="0.17" />
          <stop offset="1" stopColor="currentColor" stopOpacity="0" />
        </linearGradient>
      </defs>
      <path d={area} fill={`url(#${gradientId})`} stroke="none" />
      <path
        d={line}
        fill="none"
        stroke="currentColor"
        strokeWidth="2.2"
        strokeLinejoin="round"
        strokeLinecap="round"
        vectorEffect="non-scaling-stroke"
      />
    </svg>
  );
}

function ThumbGlyph({ item }: { item: DownloadItem }) {
  const category = item.category.toLowerCase();
  const isIso = /\.iso(?:$|[?#])/i.test(item.url) || /\.iso$/i.test(item.title);
  const platform = platformOf(item.url);
  if (platform) {
    return (
      <span
        className={`thumb-fallback platform-fallback ${categoryClass(item.category)}`}
      >
        <PlatformMark
          id={platform}
          className={`platform-mark${platform === "youtube" ? " is-wide" : ""}`}
        />
      </span>
    );
  }
  if (category === "videos") {
    return (
      <span className={`thumb-fallback ${categoryClass(item.category)}`}>
        <svg viewBox="0 0 65 44" width="65" height="44" aria-hidden="true">
          <rect width="65" height="44" rx="10" fill="#e12a2d" />
          <path
            d="M25.5 12.9c0-1.4 1.5-2.2 2.7-1.5l15.9 9.1c1.2.7 1.2 2.3 0 3l-15.9 9.1c-1.2.7-2.7-.1-2.7-1.5Z"
            fill="#ffffff"
          />
        </svg>
      </span>
    );
  }
  if (category === "documents") {
    return (
      <span className={`thumb-fallback ${categoryClass(item.category)}`}>
        <svg viewBox="0 0 44 55" width="44" height="55" aria-hidden="true">
          <path
            d="M6 0H33L44 11V49a6 6 0 0 1-6 6H6a6 6 0 0 1-6-6V6a6 6 0 0 1 6-6Z"
            fill="#b7d6e8"
          />
          <path d="M33 0L44 11H36a3 3 0 0 1-3-3Z" fill="#8db5cd" />
          <g stroke="#3a5f75" strokeWidth="2.6" strokeLinecap="round">
            <path d="M10 21h24M10 29h24M10 37h15" />
          </g>
        </svg>
      </span>
    );
  }
  if (category === "programs" && isIso) {
    return (
      <span className={`thumb-fallback ${categoryClass(item.category)}`}>
        <svg viewBox="0 0 44 44" width="46" height="46" aria-hidden="true">
          <circle cx="22" cy="22" r="18.5" fill="#e9f6fb" />
          <circle cx="22" cy="22" r="12.5" fill="none" stroke="#b3d4e2" strokeWidth="2.2" />
          <circle cx="22" cy="22" r="5.8" fill="#173c4c" />
        </svg>
        <em>ISO</em>
      </span>
    );
  }
  if (category === "audio") {
    return (
      <span className={`thumb-fallback ${categoryClass(item.category)}`}>
        <svg viewBox="0 0 32 32" width="30" height="30" aria-hidden="true">
          <path
            d="M12 23.5a4 4 0 1 1-2.5-3.7V8l16-3v14.2a4 4 0 1 1-2.5-3.7V9.2l-11 2.1Z"
            fill="#f1e8ff"
          />
        </svg>
        <em>{thumbLabel(item)}</em>
      </span>
    );
  }
  if (category === "images") {
    return (
      <span className={`thumb-fallback ${categoryClass(item.category)}`}>
        <svg viewBox="0 0 32 32" width="30" height="30" aria-hidden="true">
          <rect x="3" y="6" width="26" height="20" rx="4" fill="#e8fbf6" />
          <circle cx="11" cy="13" r="2.6" fill="#1d3f3b" />
          <path d="M7 23l6.5-6 4.5 4 3.5-3 4.5 5Z" fill="#1d3f3b" />
        </svg>
        <em>{thumbLabel(item)}</em>
      </span>
    );
  }
  const label = thumbLabel(item);
  return (
    <span className={`thumb-fallback ${categoryClass(item.category)}`}>
      <svg viewBox="0 0 32 32" width="28" height="28" aria-hidden="true">
        {category === "compressed" ? (
          <>
            <path d="M7 5h18a3 3 0 0 1 3 3v16a3 3 0 0 1-3 3H7a3 3 0 0 1-3-3V8a3 3 0 0 1 3-3Z" fill="currentColor" opacity="0.22" />
            <path d="M16 5v6m0 3v4m0 3v6" stroke="currentColor" strokeWidth="2.4" strokeLinecap="round" />
            <rect x="13" y="11" width="6" height="4" rx="1.5" fill="currentColor" />
          </>
        ) : (
          <>
            <path d="M5 9a3 3 0 0 1 3-3h6l3 3h7a3 3 0 0 1 3 3v11a3 3 0 0 1-3 3H8a3 3 0 0 1-3-3Z" fill="currentColor" />
          </>
        )}
      </svg>
      {label ? <em>{label}</em> : null}
    </span>
  );
}

export function StatusPill({ t, status }: { t: TFunction; status: DownloadItem["status"] }) {
  const labels: Record<DownloadItem["status"], string> = {
    queued: t("statusQueued"),
    expanding: t("statusExpanding"),
    downloading: t("statusDownloading"),
    paused: t("statusPaused"),
    completed: t("statusCompleted"),
    error: t("statusError"),
    canceled: t("statusCanceled"),
  };
  return <span className={`status-pill ${status}`}>{labels[status]}</span>;
}

interface DownloadRowProps {
  item: DownloadItem;
  index: number;
  total: number;
  measureRef: (node: HTMLLIElement | null) => void;
  translateY: number;
  t: TFunction;
  job: ArchiveJob | undefined;
  canPackNow: boolean;
  menuOpen: boolean;
  menuUp: boolean;
  onToggleMenu: (id: number, up: boolean) => void;
  onCloseMenu: () => void;
  onPause: (id: number) => void;
  onResume: (id: number) => void;
  onRetry: (id: number) => void;
  onRestart: (id: number) => void;
  onEditLinks: (id: number) => void;
  onRemove: (id: number) => void;
  onPlay: (id: number) => void;
  onCopy: (url: string) => void;
  onPackNow: (id: number) => void;
  onCancelArchive: (jobId: number) => void;
  onOpenFile: (id: number) => void;
  onReveal: (id: number) => void;
  onOpenPath: (path: string) => void;
  onRevealPath: (path: string) => void;
}

/** The only part of a card that follows progress: it subscribes to its own
 * id in the live store, so a batch for another download never renders it. */
const DownloadLive = memo(function DownloadLive({
  item,
  t,
  job,
}: {
  item: DownloadItem;
  t: TFunction;
  job: ArchiveJob | undefined;
}) {
  useEffect(() => {
    bumpDevCounter(`renders.live.${item.id}`);
  });
  const liveEntry = useLive(item.id);
  const live = item.status === "downloading" ? liveEntry : undefined;
  const downloaded = live?.downloadedBytes ?? item.downloadedBytes;
  const total = live?.totalBytes || item.totalBytes;
  const percent =
    live?.percent ??
    (total ? formatPercentOf(downloaded, total) : item.progress);
  const speed = live?.speedBps ?? item.speedBps;
  const eta = live?.eta || item.eta;
  const isActive = item.status === "downloading";
  // No bytes yet: the link is still being resolved. Show a quiet indeterminate
  // bar instead of a 0% one, on the exact same track height.
  const preparing = isActive && (total ?? 0) === 0 && downloaded === 0;
  return (
    <>
      <div className="progress-row">
        {preparing ? (
          <div className="preparing-bar" aria-hidden="true" />
        ) : (
          <div className="progress-track">
            <span
              style={{ width: `${Math.max(0, Math.min(100, percent))}%` }}
            />
          </div>
        )}
      </div>

      <div className="download-stats">
        {preparing ? (
          <span>{t("statusPreparingLink")}</span>
        ) : (
          <>
            <span dir="ltr">
              {formatBytes(downloaded)} /{" "}
              {total ? formatBytes(total) : t("unknown")}
            </span>
            {isActive && (
              <>
                <span className="stat-dot" aria-hidden="true">
                  ·
                </span>
                <span className="speed" dir="ltr">
                  {formatSpeed(speed)}
                </span>
              </>
            )}
            {isActive && eta && (
              <>
                <span className="stat-dot" aria-hidden="true">
                  ·
                </span>
                <span>
                  {t("etaLabel")} {eta}
                </span>
              </>
            )}
          </>
        )}
        {item.status === "error" && (item.errorCode || item.error) && (
          <span
            className="error-text"
            dir="auto"
            title={errorDetail(t, item.error)}
          >
            {errorFromParts(t, item.errorCode, item.error)}
          </span>
        )}
        {item.status === "completed" &&
          job &&
          job.state === "done" &&
          job.failures.length > 0 && (
            <span className="error-text" title={job.failures.join("\n")}>
              {t("archiveFailures", { count: job.failures.length })}
            </span>
          )}
        {item.scheduled && item.status === "queued" && (
          <span>
            {t("schedulePending", {
              time: new Date(item.notBefore * 1000).toLocaleString(),
            })}
          </span>
        )}
      </div>
    </>
  );
});

/** Status, percentage and sparkline cluster on the right side of the card. */
const DownloadSideLive = memo(function DownloadSideLive({
  item,
  t,
}: {
  item: DownloadItem;
  t: TFunction;
}) {
  const liveEntry = useLive(item.id);
  const sparkline = useSparkline(item.id);
  const live = item.status === "downloading" ? liveEntry : undefined;
  const downloaded = live?.downloadedBytes ?? item.downloadedBytes;
  const total = live?.totalBytes || item.totalBytes;
  const percent =
    live?.percent ??
    (total ? formatPercentOf(downloaded, total) : item.progress);
  const isActive = item.status === "downloading";
  const preparing = isActive && (total ?? 0) === 0 && downloaded === 0;
  const showPercent =
    (isActive && !preparing) || item.status === "paused";
  const showSpark = isActive && !preparing;
  return (
    <div className="download-side-live">
      <div className="download-side-info">
        <StatusPill t={t} status={item.status} />
        {showPercent && (
          <strong className="side-percent" dir="ltr">
            {percent.toFixed(0)}%
          </strong>
        )}
      </div>
      {showSpark && <Sparkline values={sparkline} />}
    </div>
  );
});

export const DownloadRow = memo(function DownloadRow({
  item,
  index,
  total,
  measureRef,
  translateY,
  t,
  job,
  canPackNow,
  menuOpen,
  menuUp,
  onToggleMenu,
  onCloseMenu,
  onPause,
  onResume,
  onRetry,
  onRestart,
  onEditLinks,
  onRemove,
  onPlay,
  onCopy,
  onPackNow,
  onCancelArchive,
  onOpenFile,
  onReveal,
  onOpenPath,
  onRevealPath,
}: DownloadRowProps) {
  useEffect(() => {
    bumpDevCounter(`renders.row.${item.id}`);
  });
  const canPause =
    item.status === "downloading" ||
    item.status === "queued" ||
    item.status === "expanding";
  const archiveLabel = archiveStateLabel(t, item.archiveState);
  const archiveRunning =
    item.archiveState === "queued" ||
    item.archiveState === "running" ||
    item.archiveState === "verifying";
  const archivePercent = job ? Math.max(0, Math.min(100, job.progress)) : 0;
  const preparingClass =
    item.status === "downloading" &&
    (item.totalBytes ?? 0) === 0 &&
    item.downloadedBytes === 0
      ? " preparing"
      : "";
  const isQueued = item.status === "queued" || item.status === "expanding";
  const playable =
    item.status === "completed" &&
    Boolean(item.filePath) &&
    PLAYABLE_RE.test(item.filePath);
  const hasPrimaryAction =
    item.status === "paused" || (canPause && !isQueued) || playable;
  const showMeta =
    Boolean(item.verifiedChecksum) || Boolean(archiveLabel);

  return (
    <li
      ref={measureRef}
      data-index={index}
      aria-posinset={index + 1}
      aria-setsize={total}
      className={`download-card card ${categoryClass(item.category)} ${item.status}${preparingClass}${menuOpen ? " menu-open" : ""}`}
      style={{ transform: `translateY(${translateY}px)` }}
    >
      <Thumb
        className="download-thumb"
        value={item.thumbnailUrl}
        fallback={<ThumbGlyph item={item} />}
      />

      <div className="download-body">
        <div className="download-titles">
          <strong dir="auto" title={item.title || item.url}>
            {item.title || item.url}
          </strong>
          <span className="download-host" title={item.url}>
            {hostOf(item.url)}
          </span>
        </div>

        {!isQueued && <DownloadLive item={item} t={t} job={job} />}
        {isQueued && item.scheduled && (
          <div className="download-stats">
            <span>
              {t("schedulePending", {
                time: new Date(item.notBefore * 1000).toLocaleString(),
              })}
            </span>
          </div>
        )}

        {archiveRunning && job && (
          <div className="archive-track" aria-hidden="true">
            <span style={{ width: `${archivePercent}%` }} />
          </div>
        )}

        {showMeta && (
          <div className="download-meta">
            {item.verifiedChecksum && (
              <span
                className="verified-chip"
                title={`${checksumAlgorithmLabel(t, item.verifiedChecksum)} · ${item.verifiedChecksum}`}
              >
                <Icon name="check" size={11} />
                {t("verifiedChecksum")}
              </span>
            )}
            {archiveLabel && (
              <span className={`archive-chip ${item.archiveState}`}>
                {archiveLabel}
                {archiveRunning && job
                  ? ` · ${archivePercent.toFixed(0)}%`
                  : ""}
              </span>
            )}
          </div>
        )}

        {hasPrimaryAction && (
          <div className="download-actions">
            {item.status === "paused" ? (
              <button
                type="button"
                className="btn ghost small row-action"
                onClick={() => onResume(item.id)}
              >
                <Icon name="play" size={12} />
                {t("resume")}
              </button>
            ) : (
              canPause &&
              !isQueued && (
                <button
                  type="button"
                  className="btn ghost small row-action"
                  onClick={() => onPause(item.id)}
                >
                  <Icon name="pause" size={13} />
                  {t("pause")}
                </button>
              )
            )}
            {playable && (
              <button
                type="button"
                className="btn ghost small row-action"
                onClick={() => onPlay(item.id)}
              >
                <Icon name="play" size={12} />
                {t("playInApp")}
              </button>
            )}
          </div>
        )}
      </div>

      <div className="download-side">
        <DownloadSideLive item={item} t={t} />
        {isQueued && (
          <button
            type="button"
            className="side-play"
            onClick={() => onResume(item.id)}
            aria-label={t("resume")}
            title={t("resume")}
          >
            <Icon name="play" size={17} />
          </button>
        )}
        <div className="more-menu">
          <button
            type="button"
            className="more-menu-trigger"
            aria-label={t("moreActions")}
            aria-haspopup="menu"
            aria-expanded={menuOpen}
            title={t("moreActions")}
            onClick={(event) => {
              if (menuOpen) {
                onCloseMenu();
                return;
              }
              const rect = event.currentTarget.getBoundingClientRect();
              onToggleMenu(item.id, window.innerHeight - rect.bottom < 300);
            }}
          >
            <Icon name="more" size={24} />
          </button>
          {menuOpen && (
            <>
              <div
                className={
                  menuUp ? "more-menu-panel up" : "more-menu-panel"
                }
                role="menu"
                aria-label={t("moreActions")}
              >
                {(item.status === "error" || item.status === "canceled") && (
                  <button
                    type="button"
                    role="menuitem"
                    className="more-menu-item"
                    onClick={() => {
                      onCloseMenu();
                      onRetry(item.id);
                    }}
                  >
                    {t("retry")}
                  </button>
                )}
                {(item.status === "error" ||
                  item.status === "canceled" ||
                  item.status === "paused") && (
                  <button
                    type="button"
                    role="menuitem"
                    className="more-menu-item"
                    onClick={() => {
                      onCloseMenu();
                      onRestart(item.id);
                    }}
                  >
                    {t("restartFromZero")}
                  </button>
                )}
                {item.status !== "completed" &&
                  item.status !== "downloading" &&
                  item.status !== "expanding" && (
                    <button
                      type="button"
                      role="menuitem"
                      className="more-menu-item"
                      onClick={() => {
                        onCloseMenu();
                        onEditLinks(item.id);
                      }}
                    >
                      {t("editLinks")}
                    </button>
                  )}
                {item.status === "completed" && item.filePath && (
                  <>
                    <button
                      type="button"
                      role="menuitem"
                      className="more-menu-item"
                      onClick={() => {
                        onCloseMenu();
                        onOpenFile(item.id);
                      }}
                    >
                      {t("openFile")}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="more-menu-item"
                      onClick={() => {
                        onCloseMenu();
                        onReveal(item.id);
                      }}
                    >
                      {t("revealFolder")}
                    </button>
                  </>
                )}
                {item.archiveState === "done" && item.archivePath && (
                  <>
                    <button
                      type="button"
                      role="menuitem"
                      className="more-menu-item"
                      onClick={() => {
                        onCloseMenu();
                        onOpenPath(item.archivePath);
                      }}
                    >
                      {t("archiveOpen")}
                    </button>
                    <button
                      type="button"
                      role="menuitem"
                      className="more-menu-item"
                      onClick={() => {
                        onCloseMenu();
                        onRevealPath(item.archivePath);
                      }}
                    >
                      {t("archiveReveal")}
                    </button>
                  </>
                )}
                {archiveRunning && job && (
                  <button
                    type="button"
                    role="menuitem"
                    className="more-menu-item danger"
                    onClick={() => {
                      onCloseMenu();
                      onCancelArchive(job.id);
                    }}
                  >
                    {t("archiveCancel")}
                  </button>
                )}
                {canPackNow && (
                  <button
                    type="button"
                    role="menuitem"
                    className="more-menu-item"
                    title={t("archivePackNowHint")}
                    onClick={() => {
                      onCloseMenu();
                      onPackNow(item.id);
                    }}
                  >
                    {t("archivePackNow")}
                  </button>
                )}
                <button
                  type="button"
                  role="menuitem"
                  className="more-menu-item"
                  onClick={() => {
                    onCloseMenu();
                    onCopy(item.url);
                  }}
                >
                  {t("copyUrl")}
                </button>
                <button
                  type="button"
                  role="menuitem"
                  className="more-menu-item danger"
                  onClick={() => {
                    onCloseMenu();
                    onRemove(item.id);
                  }}
                >
                  {t("remove")}
                </button>
              </div>
            </>
          )}
        </div>
      </div>
    </li>
  );
});

/** Compact live progress of the active transfers for the insight rail. */
export function RailProgress({ t }: { t: TFunction }) {
  const totals = useTotals();
  const totalBytes = totals.items.reduce(
    (sum, item) => sum + Math.max(0, item.totalBytes),
    0,
  );
  const doneBytes = totals.items.reduce(
    (sum, item) => sum + Math.max(0, Math.min(item.downloadedBytes, item.totalBytes)),
    0,
  );
  const percent =
    totalBytes > 0 ? Math.min(100, Math.round((doneBytes / totalBytes) * 100)) : 0;
  const left = Math.max(0, totalBytes - doneBytes);
  return (
    <section className="rail-card card rail-progress">
      <div className="rail-progress-head">
        <span className="rail-label">{t("railProgressLabel")}</span>
        <span className="rail-progress-total" dir="ltr">
          {percent}%
        </span>
      </div>
      <div
        className="rail-progress-bar"
        role="progressbar"
        aria-valuemin={0}
        aria-valuemax={100}
        aria-valuenow={percent}
        aria-label={t("railProgressLabel")}
      >
        <span style={{ width: `${percent}%` }} />
      </div>
      <span className="rail-progress-hint">
        {totals.items.length > 0
          ? t("railProgressHint", {
              count: totals.items.length,
              left: formatBytes(left),
            })
          : t("railProgressIdle")}
      </span>
    </section>
  );
}
