import { memo, useEffect, useMemo } from "react";
import { bumpDevCounter } from "../../devProbe";
import { errorDetail, errorFromParts } from "../../errors";
import { formatBytes, formatPercentOf, formatSpeed } from "../../format";
import type { TFunction } from "../../i18n";
import { useLive, useSparkline, useTotals } from "../../live";
import type { ArchiveJob, DownloadItem } from "../../types";
import { Icon } from "../../App";
import { Thumb } from "../Thumb";
import {
  PLAYABLE_RE,
  archiveStateLabel,
  categoryClass,
  categoryLabel,
  checksumAlgorithmLabel,
  hostOf,
  thumbLabel,
} from "./helpers";

function Sparkline({ values }: { values: number[] }) {
  const points = useMemo(() => {
    const series = values.length ? values : [0];
    const max = Math.max(...series, 1);
    const width = 120;
    const height = 30;
    if (series.length === 1) {
      return `0,${height} ${width},${height}`;
    }
    return series
      .map((value, index) => {
        const x = (index / (series.length - 1)) * width;
        const y = height - (Math.max(0, value) / max) * (height - 4) - 2;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
  }, [values]);

  return (
    <svg className="sparkline" viewBox="0 0 120 30" preserveAspectRatio="none" aria-hidden="true">
      <polyline points={points} fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round" />
    </svg>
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
  const sparkline = useSparkline(item.id);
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
          <>
            <div className="preparing-bar" aria-hidden="true" />
            <span className="progress-value" aria-hidden="true" />
          </>
        ) : (
          <>
            <div className="progress-track">
              <span
                style={{ width: `${Math.max(0, Math.min(100, percent))}%` }}
              />
            </div>
            <span className="progress-value">{percent.toFixed(0)}%</span>
          </>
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
              <span className="speed" dir="ltr">
                {formatSpeed(speed)}
              </span>
            )}
            {isActive && eta && (
              <span>
                {t("etaLabel")} {eta}
              </span>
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
        <span className="spacer" />
        {!preparing && <Sparkline values={sparkline} />}
      </div>
    </>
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
  return (
    <li
      ref={measureRef}
      data-index={index}
      aria-posinset={index + 1}
      aria-setsize={total}
      className={`download-card card ${item.status}${preparingClass}`}
      style={{ transform: `translateY(${translateY}px)` }}
    >
      <Thumb
        className="download-thumb"
        value={item.thumbnailUrl}
        fallback={
          <span className={`thumb-fallback ${categoryClass(item.category)}`}>
            {thumbLabel(item)}
          </span>
        }
      />

      <div className="download-body">
        <div className="download-top">
          <div className="download-titles">
            <strong title={item.title || item.url}>
              {item.title || item.url}
            </strong>
            <span className="muted small" title={item.url}>
              {hostOf(item.url)}
            </span>
          </div>
          <div className="download-meta">
            <span className="row-category">
              {categoryLabel(t, item.category)}
            </span>
            <StatusPill t={t} status={item.status} />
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
        </div>

        {archiveRunning && job && (
          <div className="archive-track" aria-hidden="true">
            <span style={{ width: `${archivePercent}%` }} />
          </div>
        )}

        <DownloadLive item={item} t={t} job={job} />

        <div className="download-actions">
          {item.status === "paused" ? (
            <button
              type="button"
              className="btn ghost small"
              onClick={() => onResume(item.id)}
            >
              {t("resume")}
            </button>
          ) : (
            canPause && (
              <button
                type="button"
                className="btn ghost small"
                onClick={() => onPause(item.id)}
              >
                <Icon name="pause" size={13} />
                {t("pause")}
              </button>
            )
          )}
          {item.status === "completed" &&
            item.filePath &&
            PLAYABLE_RE.test(item.filePath) && (
              <button
                type="button"
                className="btn primary small"
                onClick={() => onPlay(item.id)}
              >
                <Icon name="play" size={13} />
                {t("playInApp")}
              </button>
            )}

          <div className="more-menu">
            <button
              type="button"
              className="btn subtle small icon more-menu-trigger"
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
              <Icon name="more" size={15} />
            </button>
            {menuOpen && (
              <>
                <button
                  type="button"
                  className="more-menu-scrim"
                  tabIndex={-1}
                  aria-hidden="true"
                  onClick={onCloseMenu}
                />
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
      </div>
    </li>
  );
});

export function QueueSpeedTotal() {
  const totals = useTotals();
  return <span dir="ltr">{formatSpeed(totals.totalSpeedBps)}</span>;
}

export function RailConnections({ t }: { t: TFunction }) {
  const totals = useTotals();
  const activeConnections = totals.items.reduce(
    (sum, item) => sum + Math.max(0, item.connections),
    0,
  );
  return (
    <section className="rail-card card rail-connections">
      <div className="rail-connections-head">
        <span className="rail-label">{t("railConnectionsLabel")}</span>
        <span className="rail-connections-total" dir="ltr">
          {activeConnections}
        </span>
      </div>
      {totals.items.length > 0 ? (
        <div
          className="rail-connections-bar"
          role="img"
          aria-label={`${t("railConnectionsLabel")}: ${activeConnections}`}
        >
          {totals.items.map((item) => {
            const count = Math.max(0, item.connections);
            return (
              <span key={item.id} style={{ flexGrow: Math.max(1, count) }} />
            );
          })}
        </div>
      ) : (
        <div className="rail-connections-bar empty" aria-hidden="true" />
      )}
      <span className="rail-connections-hint">
        {totals.items.length > 0
          ? t("railConnectionsHint", { count: totals.items.length })
          : t("railConnectionsIdle")}
      </span>
    </section>
  );
}

