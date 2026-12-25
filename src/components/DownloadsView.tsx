import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type FocusEvent,
} from "react";
import {
  defaultRangeExtractor,
  useVirtualizer,
  type Range,
} from "@tanstack/react-virtual";
import { api, isTauri } from "../api";
import { batchSummary } from "../batch";
import { clipboardCandidate, singleHttpUrl } from "../clipboard";
import { bumpDevCounter, probeEnabled, probeListSnapshot } from "../devProbe";
import { errorDetail, errorFromParts, errorMessage } from "../errors";
import { sampleFilename, TEMPLATE_STYLES, templateForStyle } from "../filename";
import { formatBytes, formatPercentOf, formatSpeed } from "../format";
import { Picker } from "./Picker";
import { Thumb } from "./Thumb";
import type { TFunction, TranslationKey } from "../i18n";
import { useLive, useSparkline, useTotals } from "../live";
import type {
  ArchiveFormat,
  ArchiveJob,
  ArchiveLevel,
  ArchiveMode,
  ChecksumAlgorithm,
  DownloadItem,
  DownloadMode,
  DownloadOptions,
  DiskUsage,
  Engine,
  Preset,
  Settings,
  SiteProfile,
  TemplateStyle,
  UrlPreview,
  VideoCodec,
  VideoContainer,
} from "../types";
import { ConfirmDialog } from "./Dialog";
import { inferChecksumAlgorithm, validateChecksumInput } from "../checksum";
import { useVisibleInterval } from "../useVisibleInterval";
import { LinksModal } from "./LinksModal";
import { Icon } from "../App";

export { singleHttpUrl };

/** Sidebar status chips collapse back to "all" when pressed twice. */
export type QueueFilter = "all" | "queued" | "active" | "done";

const CHECKSUM_ALGORITHMS: { value: ChecksumAlgorithm; key: TranslationKey }[] = [
  { value: "auto", key: "checksumAuto" },
  { value: "sha256", key: "checksumSha256" },
  { value: "sha1", key: "checksumSha1" },
  { value: "md5", key: "checksumMd5" },
];

function checksumAlgorithmLabel(t: TFunction, digest: string): string {
  const algorithm = inferChecksumAlgorithm(digest);
  if (algorithm === "sha256") return t("checksumSha256");
  if (algorithm === "sha1") return t("checksumSha1");
  if (algorithm === "md5") return t("checksumMd5");
  return t("verifiedChecksum");
}

/** Applies the sidebar status chip to the queue, preserving queue order. */
export function filterQueue(
  items: DownloadItem[],
  filter: QueueFilter,
): DownloadItem[] {
  return items.filter((item) => {
    if (filter === "queued") {
      return item.status === "queued" || item.status === "expanding";
    }
    if (filter === "active") {
      return (
        item.status === "downloading" ||
        item.status === "queued" ||
        item.status === "expanding" ||
        item.status === "paused" ||
        item.archiveState === "queued" ||
        item.archiveState === "running" ||
        item.archiveState === "verifying"
      );
    }
    if (filter === "done") return item.status === "completed";
    return true;
  });
}

/** Optimistic rows never belong to the "done" tab and vanish the instant the
 * real item shows up in the queue. */
export function visiblePendingRows<T extends { id: number }>(
  items: DownloadItem[],
  pending: T[],
  filter: QueueFilter,
): T[] {
  if (filter === "done") return [];
  return pending.filter((row) => !items.some((item) => item.id === row.id));
}

type Notify = (
  kind: "info" | "error" | "success",
  text: string,
  action?: { label: string; onClick: () => void },
) => void;

// The hosted demo starts with a ready-to-go list so the primary action shows
// at full strength instead of sitting disabled and washed out.
const DEMO_URLS = [
  "https://releases.ubuntu.com/24.04/ubuntu-24.04.iso",
  "https://www.youtube.com/watch?v=calm-download-manager",
].join("\n");

// Mirrors the reference preview: about two thirds of a 256 GB volume in use.
const DEMO_DISK_TOTAL = 256 * 1024 ** 3;
const DEMO_DISK: DiskUsage = {
  totalBytes: DEMO_DISK_TOTAL,
  availableBytes: Math.round(DEMO_DISK_TOTAL * 0.32),
};

function demoPreview(): boolean {
  if (isTauri || typeof window === "undefined") return false;
  return new URLSearchParams(window.location.search).has("demo");
}

const MODES: { value: DownloadMode; key: string; hintKey: string }[] = [
  { value: "auto", key: "modeAuto", hintKey: "modeAutoHint" },
  { value: "audio", key: "modeAudio", hintKey: "modeAudioHint" },
  { value: "mute", key: "modeMute", hintKey: "modeMuteHint" },
];

const VIDEO_CODECS: { value: VideoCodec; key: string }[] = [
  { value: "auto", key: "videoCodecAuto" },
  { value: "h264", key: "videoCodecH264" },
  { value: "av1", key: "videoCodecAv1" },
];

const VIDEO_CONTAINERS: { value: VideoContainer; key: string }[] = [
  { value: "auto", key: "videoContainerAuto" },
  { value: "mp4", key: "videoContainerMp4" },
  { value: "mkv", key: "videoContainerMkv" },
  { value: "webm", key: "videoContainerWebm" },
];

/** A paste auto-starts only when the clipboard is exactly one http(s) link. */

function labelKey(key: string): Parameters<TFunction>[0] {
  return key as Parameters<TFunction>[0];
}

const PRESETS: { value: Preset; key: string }[] = [
  { value: "best", key: "presetBest" },
  { value: "4k", key: "preset4k" },
  { value: "1440p", key: "preset1440" },
  { value: "1080p", key: "preset1080" },
  { value: "720p", key: "preset720" },
  { value: "480p", key: "preset480" },
  { value: "360p", key: "preset360" },
  { value: "audio_mp3", key: "presetMp3" },
  { value: "audio_flac", key: "presetFlac" },
];

const PLAYABLE_RE = /\.(mp4|m4v|webm|mov|mkv|avi|flv|ts|mp3|m4a|aac|ogg|opus|flac|wav)$/i;

const ALREADY_COMPRESSED_RE =
  /\.(mp4|m4v|mkv|webm|mov|avi|flv|ts|mp3|m4a|aac|ogg|opus|flac|wav|zip|7z|rar|gz|xz|bz2|zst|jpe?g|png|gif|webp|avif)$/i;

const ARCHIVE_FORMATS: { value: ArchiveFormat; label: string }[] = [
  { value: "zip", label: "ZIP" },
  { value: "sevenz", label: "7z" },
  { value: "targz", label: "tar.gz" },
];

const ARCHIVE_LEVELS: { value: ArchiveLevel; key: string }[] = [
  { value: "store", key: "archiveLevelStore" },
  { value: "fast", key: "archiveLevelFast" },
  { value: "normal", key: "archiveLevelNormal" },
  { value: "maximum", key: "archiveLevelMaximum" },
];

const ARCHIVE_MODES: { value: ArchiveMode; key: string }[] = [
  { value: "batch", key: "archiveModeBatch" },
  { value: "link", key: "archiveModeLink" },
];

export function parseProfiles(raw: string): SiteProfile[] {
  try {
    const parsed = JSON.parse(raw || "[]");
    return Array.isArray(parsed) ? (parsed as SiteProfile[]) : [];
  } catch {
    return [];
  }
}

export function hostMatches(host: string, target: string): boolean {
  const clean = host.trim().toLowerCase().replace(/^www\./, "");
  const value = target.trim().toLowerCase().replace(/^www\./, "");
  if (!clean || !value) return false;
  return value === clean || value.endsWith(`.${clean}`);
}

export function urlHost(value: string): string {
  try {
    return new URL(value).hostname.toLowerCase();
  } catch {
    return "";
  }
}

export function hostOf(value: string): string {
  try {
    return new URL(value).hostname;
  } catch {
    return value;
  }
}

function archiveStateLabel(t: TFunction, state: string): string | null {
  switch (state) {
    case "queued":
      return t("archiveStateQueued");
    case "running":
      return t("archiveStateRunning");
    case "verifying":
      return t("archiveStateVerifying");
    case "done":
      return t("archiveStateDone");
    case "failed":
      return t("archiveStateFailed");
    case "canceled":
      return t("archiveStateCanceled");
    default:
      return null;
  }
}

export function jobForItem(item: DownloadItem, jobs: ArchiveJob[]): ArchiveJob | undefined {
  return jobs.find(
    (job) =>
      job.batchId === item.batchId &&
      (job.groupId === "" || job.groupId === item.groupId) &&
      job.state !== "canceled" &&
      job.state !== "failed",
  );
}

export function categoryClass(category: string): string {
  switch (category.toLowerCase()) {
    case "programs":
      return "cat-programs";
    case "videos":
      return "cat-videos";
    case "audio":
      return "cat-audio";
    case "documents":
      return "cat-documents";
    case "compressed":
      return "cat-compressed";
    case "images":
      return "cat-images";
    default:
      return "cat-other";
  }
}

function categoryLabel(t: TFunction, category: string): string {
  switch (category.toLowerCase()) {
    case "videos":
      return t("categoryVideos");
    case "audio":
      return t("categoryAudio");
    case "documents":
      return t("categoryDocuments");
    case "programs":
      return t("categoryPrograms");
    case "compressed":
      return t("categoryCompressed");
    case "images":
      return t("categoryImages");
    default:
      return t("categoryFile");
  }
}

export function thumbLabel(item: DownloadItem): string {
  switch (item.category.toLowerCase()) {
    case "videos":
      return "VID";
    case "audio":
      return "AUD";
    case "images":
      return "IMG";
    case "documents":
      return "DOC";
    case "programs":
      return "APP";
    case "compressed":
      return "ZIP";
    default:
      return "FILE";
  }
}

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

function StatusPill({ t, status }: { t: TFunction; status: DownloadItem["status"] }) {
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

const DownloadRow = memo(function DownloadRow({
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

function QueueSpeedTotal() {
  const totals = useTotals();
  return <span dir="ltr">{formatSpeed(totals.totalSpeedBps)}</span>;
}

function RailConnections({ t }: { t: TFunction }) {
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

export function DownloadsView({
  t,
  settings,
  items,
  archiveJobs,
  onChanged,
  onPlay,
  onSaveSettings,
  queueFilter,
  onQueueFilterChange,
  notify,
}: {
  t: TFunction;
  settings: Settings;
  items: DownloadItem[];
  archiveJobs: ArchiveJob[];
  onChanged: () => void;
  onPlay: (id: number) => void;
  onSaveSettings: (next: Settings) => void | Promise<void>;
  queueFilter: QueueFilter;
  onQueueFilterChange: (next: QueueFilter) => void;
  notify: Notify;
}) {
  const [urls, setUrls] = useState(() => (demoPreview() ? DEMO_URLS : ""));
  const [disk, setDisk] = useState<DiskUsage | null>(() => (demoPreview() ? DEMO_DISK : null));
  const [mode, setMode] = useState<DownloadMode>("auto");
  const [engine, setEngine] = useState<Engine>("auto");
  const [preset, setPreset] = useState<Preset>(settings.preset);
  const [videoFormatId, setVideoFormatId] = useState("");
  const [audioFormatId, setAudioFormatId] = useState("");
  const [connections, setConnections] = useState(settings.idmConnections);
  const [allowPlaylist, setAllowPlaylist] = useState(false);
  const [downloadSubtitles, setDownloadSubtitles] = useState(false);
  const [subtitleLangs, setSubtitleLangs] = useState("en");
  const [advanced, setAdvanced] = useState(false);
  const [template, setTemplate] = useState(settings.template);
  const [templateStyle, setTemplateStyle] = useState<TemplateStyle>(
    settings.templateStyle,
  );
  const [videoCodec, setVideoCodec] = useState<VideoCodec>(settings.videoCodec);
  const [videoContainer, setVideoContainer] = useState<VideoContainer>(
    settings.videoContainer,
  );
  const [embedMetadata, setEmbedMetadata] = useState(settings.embedMetadata);
  const [embedThumbnail, setEmbedThumbnail] = useState(settings.embedThumbnail);
  const [proxy, setProxy] = useState(settings.proxy);
  const [rateLimit, setRateLimit] = useState(settings.rateLimit);
  const [expectedChecksum, setExpectedChecksum] = useState("");
  const [checksumAlgorithm, setChecksumAlgorithm] = useState<ChecksumAlgorithm>("auto");
  const [trimStart, setTrimStart] = useState("");
  const [trimEnd, setTrimEnd] = useState("");
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<UrlPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [pendingRemove, setPendingRemove] = useState<DownloadItem | null>(null);
  const [pendingRestart, setPendingRestart] = useState<DownloadItem | null>(null);
  const [editLinksFor, setEditLinksFor] = useState<DownloadItem | null>(null);
  const [confirmClearFinished, setConfirmClearFinished] = useState(false);
  const [dragActive, setDragActive] = useState(false);
  const [archiveEnabled, setArchiveEnabled] = useState(false);
  const [archiveFormat, setArchiveFormat] = useState<ArchiveFormat>(
    settings.archiveDefaultFormat,
  );
  const [archiveMode, setArchiveMode] = useState<ArchiveMode>(
    settings.archiveDefaultMode,
  );
  const [archiveLevel, setArchiveLevel] = useState<ArchiveLevel>(
    settings.archiveDefaultLevel,
  );
  const [archiveLevelTouched, setArchiveLevelTouched] = useState(false);
  const [archiveDelete, setArchiveDelete] = useState(
    settings.archiveDeleteOriginals,
  );
  const [archiveName, setArchiveName] = useState(settings.archiveNameTemplate);
  const [archivePassword, setArchivePassword] = useState("");
  const [archiveSplit, setArchiveSplit] = useState(settings.archiveSplitSize);
  const [scheduleAt, setScheduleAt] = useState("");
  // Rows added optimistically: they appear the moment the backend accepts the
  // link, then hand over to the real item as soon as it reaches the queue.
  const [pending, setPending] = useState<{ id: number; url: string }[]>([]);
  const [menuFor, setMenuFor] = useState<number | null>(null);
  const [menuUp, setMenuUp] = useState(false);
  const pendingTimers = useRef<number[]>([]);
  const fileInput = useRef<HTMLInputElement | null>(null);
  const urlsRef = useRef(urls);
  const clipboardSeen = useRef<string | null>(null);
  const clipboardBlocked = useRef(false);
  const itemsRef = useRef(items);
  const listRef = useRef<HTMLUListElement | null>(null);
  const [scroller, setScroller] = useState<HTMLElement | null>(null);
  const [scrollMargin, setScrollMargin] = useState(0);
  const [focusedIndex, setFocusedIndex] = useState<number | null>(null);

  useEffect(() => {
    bumpDevCounter("renders.downloads");
  });
  useEffect(() => {
    probeListSnapshot("queue", listRef.current, scroller);
  });
  useEffect(() => {
    if (!probeEnabled || !scroller) return;
    const onScroll = () => probeListSnapshot("queue", listRef.current, scroller);
    scroller.addEventListener("scroll", onScroll, { passive: true });
    return () => scroller.removeEventListener("scroll", onScroll);
  }, [scroller]);
  useEffect(() => {
    urlsRef.current = urls;
  }, [urls]);
  // Enabling or disabling clipboard watching starts a fresh watch session:
  // the next read establishes a new baseline and clipboard errors may report
  // once more.
  useEffect(() => {
    clipboardSeen.current = null;
    clipboardBlocked.current = false;
  }, [settings.clipboardWatch]);
  useEffect(() => {
    itemsRef.current = items;
  }, [items]);

  useEffect(() => {
    if (demoPreview()) {
      setDisk(DEMO_DISK);
      return;
    }
    if (!isTauri || !settings.downloadDir) return;
    let cancelled = false;
    void api
      .diskUsage(settings.downloadDir)
      .then((info) => {
        if (!cancelled) setDisk(info);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [settings.downloadDir]);

  useEffect(() => {
    // Never leave an encryption secret resident after submission or when the
    // archive setup is switched off.
    if (!archiveEnabled) setArchivePassword("");
  }, [archiveEnabled]);

  const profiles = useMemo(
    () => parseProfiles(settings.siteProfiles),
    [settings.siteProfiles],
  );

  const scheduleValue = useMemo(() => {
    if (!scheduleAt) return 0;
    const parsed = new Date(scheduleAt).getTime();
    if (!Number.isFinite(parsed)) return 0;
    return Math.floor(parsed / 1000);
  }, [scheduleAt]);

  const checksumHint = useMemo(
    () => validateChecksumInput(expectedChecksum, checksumAlgorithm),
    [expectedChecksum, checksumAlgorithm],
  );

  const buildOptions = useCallback(
    (): DownloadOptions => ({
      downloadDir: settings.downloadDir,
      preset,
      template,
      concurrentFragments: settings.concurrentFragments,
      sponsorblockEnabled: settings.sponsorblockEnabled,
      sponsorblockMode: settings.sponsorblockMode,
      sponsorblockCategories: settings.sponsorblockCategories,
      trimStart,
      trimEnd,
      proxy,
      rateLimit,
      engine,
      allowPlaylist,
      downloadSubtitles,
      subtitleLangs,
      connections,
      videoFormatId,
      audioFormatId,
      archive: {
        enabled: archiveEnabled,
        format: archiveFormat,
        mode: archiveMode,
        level: archiveLevel,
        deleteOriginals: archiveDelete,
        nameTemplate: archiveName.trim() || "batch_%(date)s",
        password: archivePassword,
        splitSize: archiveSplit.trim(),
        verify: settings.archiveVerify,
      },
      scheduledAt: scheduleValue,
      downloadMode: mode,
      videoCodec,
      videoContainer,
      templateStyle,
      embedMetadata,
      embedThumbnail,
      expectedChecksum: expectedChecksum.trim(),
      checksumAlgorithm,
    }),
    [
      settings,
      preset,
      template,
      templateStyle,
      mode,
      videoCodec,
      videoContainer,
      embedMetadata,
      embedThumbnail,
      expectedChecksum,
      checksumAlgorithm,
      trimStart,
      trimEnd,
      proxy,
      rateLimit,
      engine,
      allowPlaylist,
      downloadSubtitles,
      subtitleLangs,
      connections,
      videoFormatId,
      audioFormatId,
      archiveEnabled,
      archiveFormat,
      archiveMode,
      archiveLevel,
      archiveDelete,
      archiveName,
      archivePassword,
      archiveSplit,
      scheduleValue,
    ],
  );

  const firstUrl = useMemo(
    () => urls.split(/\r?\n/).map((line) => line.trim()).find(Boolean) ?? "",
    [urls],
  );

  const linkCount = useMemo(
    () => urls.split(/\r?\n/).map((line) => line.trim()).filter(Boolean).length,
    [urls],
  );

  const batch = useMemo(() => batchSummary(urls), [urls]);

  const submitUrls = useCallback(
    async (list: string[], autoFromPaste = false) => {
      if (!list.length) {
        notify("error", t("noValidUrls"));
        return null;
      }
      if (scheduleAt && scheduleValue * 1000 <= Date.now()) {
        notify("error", t("scheduleFutureError"));
        return null;
      }
      if (!isTauri) {
        const demo = demoPreview();
        notify(demo ? "info" : "error", t(demo ? "demoModeHint" : "backendUnavailable"));
        return null;
      }
      setBusy(true);
      try {
        const summary = await api.addDownloads(list, buildOptions());
        const addedRows = summary.results
          .filter((result) => result.status === "added" && result.id !== null)
          .map((result) => ({ id: result.id as number, url: result.url }));
        if (addedRows.length) {
          setPending((current) => {
            const fresh = new Set(addedRows.map((row) => row.id));
            return [...current.filter((row) => !fresh.has(row.id)), ...addedRows];
          });
          const ids = addedRows.map((row) => row.id);
          const timer = window.setTimeout(() => {
            pendingTimers.current = pendingTimers.current.filter(
              (entry) => entry !== timer,
            );
            setPending((current) => current.filter((row) => !ids.includes(row.id)));
          }, 20000);
          pendingTimers.current.push(timer);
        }
        if (autoFromPaste && summary.added === 1 && addedRows.length === 1) {
          const targetId = addedRows[0].id;
          notify("success", t("pasteStartedToast"), {
            label: t("undo"),
            onClick: () => {
              void (async () => {
                try {
                  await api.removeDownload(targetId);
                  onChanged();
                  notify("info", t("undoneToast"));
                } catch (error) {
                  notify("error", errorMessage(t, error));
                }
              })();
            },
          });
        } else {
          const parts = [
            t("addSummaryAdded", { count: summary.added }),
            t("addSummaryDuplicates", { count: summary.duplicates }),
            t("addSummaryInvalid", { count: summary.invalid }),
          ];
          const firstInvalid = summary.results.find(
            (result) =>
              result.status === "invalid" && (result.code || result.message),
          );
          if (summary.invalid > 0 && firstInvalid) {
            parts.push(errorFromParts(t, firstInvalid.code, firstInvalid.message));
          }
          notify(summary.added > 0 ? "success" : "info", parts.join(" · "));
        }
        setUrls("");
        urlsRef.current = "";
        setPreview(null);
        setScheduleAt("");
        setArchivePassword("");
        setExpectedChecksum("");
        setChecksumAlgorithm("auto");
        onChanged();
        return summary;
      } catch (error) {
        notify("error", errorMessage(t, error));
        return null;
      } finally {
        setBusy(false);
      }
    },
    [buildOptions, notify, t, onChanged, scheduleAt, scheduleValue],
  );

  const maybeAutoStartFromPaste = useCallback(
    async (text: string): Promise<boolean> => {
      if (!settings.pasteStartsDownload) return false;
      if (urlsRef.current.trim() !== "") return false;
      const single = singleHttpUrl(text);
      if (!single) return false;
      setUrls(single);
      urlsRef.current = single;
      await submitUrls([single], true);
      return true;
    },
    [settings.pasteStartsDownload, submitUrls],
  );

  const pollClipboard = useCallback(async () => {
    if (!isTauri || !settings.clipboardWatch) return;
    if (clipboardBlocked.current) return;
    if (
      typeof document !== "undefined" &&
      typeof document.hasFocus === "function" &&
      !document.hasFocus()
    ) {
      return;
    }
    try {
      if (!navigator.clipboard?.readText) throw new Error("unavailable");
      const text = await navigator.clipboard.readText();
      const previous = clipboardSeen.current;
      const candidate = clipboardCandidate(previous, text, settings.clipboardWatch);
      clipboardSeen.current = text;
      if (!candidate) return;
      notify("info", t("clipboardFoundToast"), {
        label: t("clipboardFoundAdd"),
        onClick: () => {
          void submitUrls([candidate], false);
        },
      });
    } catch {
      if (clipboardBlocked.current) return;
      clipboardBlocked.current = true;
      notify("error", t("clipboardUnavailable"));
    }
  }, [notify, settings.clipboardWatch, submitUrls, t]);

  useVisibleInterval(() => {
    void pollClipboard();
  }, 1500);

  const pasteFromClipboard = useCallback(async () => {
    try {
      if (!navigator.clipboard?.readText) throw new Error("unavailable");
      const text = await navigator.clipboard.readText();
      if (await maybeAutoStartFromPaste(text)) return;
      const lines = text
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line && !line.startsWith("#"));
      if (!lines.length) {
        notify("info", t("clipboardEmpty"));
        return;
      }
      setUrls((current) => {
        const existing = current
          .split(/\r?\n/)
          .map((line) => line.trim())
          .filter(Boolean);
        const seen = new Set(existing);
        for (const line of lines) {
          if (!seen.has(line)) {
            seen.add(line);
            existing.push(line);
          }
        }
        return existing.join("\n");
      });
      notify("success", t("pasted"));
    } catch {
      notify("error", t("clipboardUnavailable"));
    }
  }, [maybeAutoStartFromPaste, notify, t]);

  useEffect(() => {
    const onQuickPaste = () => {
      void pasteFromClipboard();
    };
    window.addEventListener("zylra:quick-paste", onQuickPaste);
    return () => window.removeEventListener("zylra:quick-paste", onQuickPaste);
  }, [pasteFromClipboard]);

  const inspect = useCallback(async () => {
    if (!isTauri || !firstUrl) return;
    setPreviewing(true);
    setPreview(null);
    try {
      setPreview(await api.probeUrlPreview(firstUrl));
    } catch (error) {
      notify("error", errorMessage(t, error));
    } finally {
      setPreviewing(false);
    }
  }, [firstUrl, notify, t]);

  const add = useCallback(async () => {
    const list = urls
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    await submitUrls(list);
  }, [urls, submitUrls]);

  const importFile = useCallback(
    async (file: File | undefined) => {
      if (!file) return;
      try {
        const text = await file.text();
        const lines = text
          .split(/\r?\n/)
          .map((line) => line.trim())
          .filter((line) => line && !line.startsWith("#"));
        setUrls((current) => [current, ...lines].filter(Boolean).join("\n"));
        notify("info", t("fileImported", { count: lines.length }));
      } catch (error) {
        notify("error", errorMessage(t, error));
      }
    },
    [notify, t],
  );

  useEffect(() => {
    setPreset(settings.preset);
    setConnections(settings.idmConnections);
    setTemplate(settings.template);
    setTemplateStyle(settings.templateStyle);
    setVideoCodec(settings.videoCodec);
    setVideoContainer(settings.videoContainer);
    setEmbedMetadata(settings.embedMetadata);
    setEmbedThumbnail(settings.embedThumbnail);
    setProxy(settings.proxy);
    setRateLimit(settings.rateLimit);
    setArchiveFormat(settings.archiveDefaultFormat);
    setArchiveMode(settings.archiveDefaultMode);
    setArchiveLevel(settings.archiveDefaultLevel);
    setArchiveLevelTouched(false);
    setArchiveDelete(settings.archiveDeleteOriginals);
    setArchiveName(settings.archiveNameTemplate);
    setArchiveSplit(settings.archiveSplitSize);
  }, [
    settings.preset,
    settings.idmConnections,
    settings.template,
    settings.templateStyle,
    settings.videoCodec,
    settings.videoContainer,
    settings.embedMetadata,
    settings.embedThumbnail,
    settings.proxy,
    settings.rateLimit,
    settings.archiveDefaultFormat,
    settings.archiveDefaultMode,
    settings.archiveDefaultLevel,
    settings.archiveDeleteOriginals,
    settings.archiveNameTemplate,
    settings.archiveSplitSize,
  ]);

  // A matching site profile seeds the composer as soon as its host appears.
  useEffect(() => {
    if (!profiles.length || !firstUrl) return;
    const host = urlHost(firstUrl);
    if (!host) return;
    const profile = profiles.find((entry) => hostMatches(entry.host, host));
    if (!profile) return;
    if (profile.preset) setPreset(profile.preset);
    if (profile.engine) setEngine(profile.engine);
    if (profile.connections) setConnections(profile.connections);
    setArchiveEnabled(profile.compress);
    if (profile.format) setArchiveFormat(profile.format);
    if (profile.level) setArchiveLevel(profile.level);
    setArchiveDelete(Boolean(profile.deleteOriginals));
  }, [firstUrl, profiles]);

  // Avoid spending CPU recompressing media, archives, and images that are
  // already compressed. Respect an explicit level choice by the user.
  const smartStore = useMemo(() => {
    const sources = urls
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    if (!sources.length) return false;
    return sources.every((source) => {
      const candidate = source === firstUrl
        ? preview?.fileName || preview?.title || source
        : source;
      return ALREADY_COMPRESSED_RE.test(candidate);
    });
  }, [firstUrl, preview?.fileName, preview?.title, urls]);

  useEffect(() => {
    if (!smartStore || archiveLevelTouched) return;
    setArchiveLevel("store");
  }, [smartStore, archiveLevelTouched]);

  // Optimistic rows hand over to their real queue item as soon as it lands.
  useEffect(() => {
    if (!pending.length) return;
    const known = new Set(items.map((item) => item.id));
    const remaining = pending.filter((row) => !known.has(row.id));
    if (remaining.length !== pending.length) setPending(remaining);
  }, [items, pending]);

  useEffect(
    () => () => {
      pendingTimers.current.forEach((timer) => window.clearTimeout(timer));
      pendingTimers.current = [];
    },
    [],
  );

  useEffect(() => {
    if (menuFor === null) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setMenuFor(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [menuFor]);



  useEffect(() => {
    const onDragOver = (event: DragEvent) => {
      if (event.dataTransfer?.types.includes("Files") || event.dataTransfer?.types.includes("text/uri-list") || event.dataTransfer?.types.includes("text/plain")) {
        event.preventDefault();
        setDragActive(true);
      }
    };
    const onDragLeave = (event: DragEvent) => {
      if (!event.relatedTarget) setDragActive(false);
    };
    const onDrop = (event: DragEvent) => {
      event.preventDefault();
      setDragActive(false);
      const text = event.dataTransfer?.getData("text/plain") ?? "";
      const uriList = event.dataTransfer?.getData("text/uri-list") ?? "";
      const dropped = (text || uriList)
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line && !line.startsWith("#"));
      if (dropped.length) {
        setUrls((current) => [current, ...dropped].filter(Boolean).join("\n"));
        return;
      }
      const file = event.dataTransfer?.files?.[0];
      if (file) void importFile(file);
    };
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("dragleave", onDragLeave);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("dragleave", onDragLeave);
      window.removeEventListener("drop", onDrop);
    };
  }, [importFile]);

  const act = useCallback(
    async (action: () => Promise<unknown>) => {
      try {
        await action();
        onChanged();
      } catch (error) {
        notify("error", errorMessage(t, error));
      }
    },
    [notify, onChanged, t],
  );

  const filtered = useMemo(
    () => filterQueue(items, queueFilter),
    [items, queueFilter],
  );

  const pendingRows = useMemo(
    () => visiblePendingRows(items, pending, queueFilter),
    [items, pending, queueFilter],
  );

  const totalRows = pendingRows.length + filtered.length;
  const totalRowsRef = useRef(totalRows);
  totalRowsRef.current = totalRows;
  const focusedIndexRef = useRef<number | null>(null);
  focusedIndexRef.current = focusedIndex;
  // Keep the focused row mounted while it is off-screen so keyboard focus is
  // never dropped by windowing.
  const rangeExtractor = useCallback((range: Range) => {
    const indices = defaultRangeExtractor(range);
    const focused = focusedIndexRef.current;
    if (
      focused !== null &&
      focused >= 0 &&
      focused < totalRowsRef.current &&
      !indices.includes(focused)
    ) {
      indices.push(focused);
    }
    return indices;
  }, []);
  const rowGap = settings.density === "compact" ? 5 : 8;
  const virtualizer = useVirtualizer({
    count: totalRows,
    getScrollElement: () => scroller,
    estimateSize: () => 132,
    overscan: 6,
    gap: rowGap,
    scrollMargin,
    rangeExtractor,
    getItemKey: (index) => {
      if (index < pendingRows.length) return `pending-${pendingRows[index].id}`;
      const item = filtered[index - pendingRows.length];
      return item ? item.id : index;
    },
  });

  const measureScrollMargin = useCallback(() => {
    const list = listRef.current;
    if (!list || !scroller) return;
    const next = Math.max(
      0,
      list.getBoundingClientRect().top -
        scroller.getBoundingClientRect().top +
        scroller.scrollTop,
    );
    setScrollMargin((current) =>
      Math.abs(current - next) < 0.5 ? current : next,
    );
  }, [scroller]);

  // Runs after every commit so a growing composer or a window resize keeps the
  // list offset in sync with the scroll container.
  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const found = list.closest<HTMLElement>(".app-main");
    if (found && found !== scroller) setScroller(found);
    measureScrollMargin();
  });

  useEffect(() => {
    if (!scroller) return;
    const measure = () => measureScrollMargin();
    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      observer = new ResizeObserver(measure);
      observer.observe(scroller);
    }
    window.addEventListener("resize", measure);
    return () => {
      observer?.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [scroller, measureScrollMargin]);

  useEffect(() => {
    setFocusedIndex(null);
  }, [queueFilter]);

  const handleFocus = useCallback((event: FocusEvent<HTMLUListElement>) => {
    const target = (event.target as HTMLElement).closest<HTMLElement>(
      "li[data-index]",
    );
    if (!target) return;
    const index = Number(target.dataset.index);
    if (!Number.isNaN(index)) setFocusedIndex(index);
  }, []);

  const handleBlur = useCallback((event: FocusEvent<HTMLUListElement>) => {
    const next = event.relatedTarget as Node | null;
    if (!next || !event.currentTarget.contains(next)) setFocusedIndex(null);
  }, []);

  const copy = useCallback(
    async (value: string) => {
      try {
        await navigator.clipboard.writeText(value);
        notify("info", t("copied"));
      } catch {
        notify("error", t("actionFailed"));
      }
    },
    [notify, t],
  );

  const completedGroups = useMemo(() => {
    const groups = new Set<string>();
    const batches = new Set<string>();
    for (const entry of items) {
      if (entry.status !== "completed") continue;
      if (entry.groupId) groups.add(entry.groupId);
      batches.add(entry.batchId);
    }
    return { groups, batches };
  }, [items]);

  const toggleMenu = useCallback((id: number, up: boolean) => {
    setMenuFor((current) => (current === id ? null : id));
    setMenuUp(up);
  }, []);
  const closeMenu = useCallback(() => setMenuFor(null), []);
  const pauseRow = useCallback(
    (id: number) => {
      void act(() => api.pauseDownload(id));
    },
    [act],
  );
  const resumeRow = useCallback(
    (id: number) => {
      void act(() => api.resumeDownload(id));
    },
    [act],
  );
  const retryRow = useCallback(
    (id: number) => {
      void act(() => api.retryDownload(id));
    },
    [act],
  );
  const restartRow = useCallback((id: number) => {
    const target = itemsRef.current.find((item) => item.id === id);
    if (target) setPendingRestart(target);
  }, []);
  const removeRow = useCallback((id: number) => {
    const target = itemsRef.current.find((item) => item.id === id);
    if (target) setPendingRemove(target);
  }, []);
  const editLinksRow = useCallback((id: number) => {
    const target = itemsRef.current.find((item) => item.id === id);
    if (target) setEditLinksFor(target);
  }, []);
  const packNowRow = useCallback(
    (id: number) => {
      void act(async () => {
        await api.packNow(id);
        notify("info", t("archiveStateQueued"));
      });
    },
    [act, notify, t],
  );
  const cancelArchiveRow = useCallback(
    (jobId: number) => {
      void act(() => api.cancelArchiveJob(jobId));
    },
    [act],
  );
  const openFileRow = useCallback(
    (id: number) => {
      void act(() => api.openDownloadedFile(id));
    },
    [act],
  );
  const revealRow = useCallback(
    (id: number) => {
      void act(() => api.revealInFolder(id));
    },
    [act],
  );
  const openPathRow = useCallback(
    (path: string) => {
      void act(() => api.openPath(path));
    },
    [act],
  );
  const revealPathRow = useCallback(
    (path: string) => {
      void act(() => api.revealPath(path));
    },
    [act],
  );

  const chooseMode = useCallback((next: DownloadMode) => {
    setMode(next);
    if (next !== "auto") {
      setEngine((current) => (current === "idm" ? "auto" : current));
    }
    if (next === "audio") setVideoFormatId("");
    if (next === "mute") setAudioFormatId("");
  }, []);

  const chooseCodec = useCallback((next: VideoCodec) => {
    setVideoCodec(next);
    setVideoContainer((current) =>
      next === "h264" && current === "webm" ? "mp4" : current,
    );
  }, []);

  const chooseContainer = useCallback((next: VideoContainer) => {
    setVideoContainer(next);
    setVideoCodec((current) =>
      next === "webm" && current === "h264" ? "auto" : current,
    );
  }, []);

  const resolvedTemplate = templateForStyle(templateStyle, template);
  const filenamePreview = useMemo(
    () =>
      sampleFilename({
        template: resolvedTemplate,
        preview,
        mode,
        videoFormatId,
        audioFormatId,
        container: videoContainer,
        sampleTitle: t("filenameSampleTitle"),
        sampleUploader: t("filenameSampleUploader"),
      }),
    [
      resolvedTemplate,
      preview,
      mode,
      videoFormatId,
      audioFormatId,
      videoContainer,
      t,
    ],
  );
  const activeMode = MODES.find((entry) => entry.value === mode) ?? MODES[0];
  const diskUsed = disk ? Math.max(0, disk.totalBytes - disk.availableBytes) : 0;
  const diskPercent =
    disk && disk.totalBytes > 0
      ? Math.min(100, Math.round((diskUsed / disk.totalBytes) * 100))
      : 0;
  const ringRadius = 24;
  const ringCircumference = 2 * Math.PI * ringRadius;
  const ringOffset = ringCircumference * (1 - diskPercent / 100);

  const focusComposer = useCallback(() => {
    const input = document.getElementById("composer-urls");
    if (!input) return;
    input.scrollIntoView({ behavior: "smooth", block: "center" });
    input.focus({ preventScroll: true });
  }, []);

  return (
    <div className="view downloads-view">
      <div className="downloads-layout">
        <div className="downloads-main">
      <section className="composer card">
        <div className="composer-head">
          <div className="composer-heading">
            <div className="composer-title">
              <h2>{t("sectionAdd")}</h2>
              {linkCount > 0 && (
                <span className="link-count ready">
                  {t("linksReady", { count: linkCount })}
                </span>
              )}
              {batch.hasPattern && !batch.invalid && (
                <span className="link-count">
                  {t("batchPatternHint", { count: batch.expanded })}
                </span>
              )}
              {batch.invalid && (
                <span className="field-hint field-hint-error">
                  {t("batchPatternInvalid")}
                </span>
              )}
            </div>
            <p className="composer-hint">{t("composerLead")}</p>
          </div>
          <div className="composer-tools">
            <button
              type="button"
              className="btn ghost small"
              onClick={() => void pasteFromClipboard()}
              title={`${t("quickPasteTitle")} · Ctrl+Shift+V`}
            >
              <Icon name="clipboard" size={15} />
              <span>{t("paste")}</span>
            </button>
            {linkCount > 0 && (
              <button
                type="button"
                className="btn subtle small icon"
                onClick={() => {
                  setUrls("");
                  setPreview(null);
                }}
                title={t("clearLinks")}
                aria-label={t("clearLinks")}
              >
                <Icon name="trash" size={15} />
              </button>
            )}
            <button
              type="button"
              className="btn ghost small"
              onClick={() => fileInput.current?.click()}
            >
              <Icon name="upload" size={15} />
              <span>{t("importTxt")}</span>
            </button>
            <input
              ref={fileInput}
              type="file"
              accept=".txt,text/plain"
              hidden
              onChange={(event) => {
                void importFile(event.target.files?.[0]);
                event.target.value = "";
              }}
            />
          </div>
        </div>

        <div className="composer-main">
          <div className="link-bench">
            <textarea
              id="composer-urls"
              className="url-input"
              dir="ltr"
              rows={5}
              spellCheck={false}
              value={urls}
              placeholder={t("urlsPlaceholder2")}
              onPaste={(event) => {
                if (!settings.pasteStartsDownload || urlsRef.current.trim() !== "") return;
                const text = event.clipboardData?.getData("text/plain") ?? "";
                const single = singleHttpUrl(text);
                if (!single) return;
                event.preventDefault();
                setUrls(single);
                urlsRef.current = single;
                void submitUrls([single], true);
              }}
              onChange={(event) => {
                setUrls(event.target.value);
                if (videoFormatId || audioFormatId) {
                  setVideoFormatId("");
                  setAudioFormatId("");
                }
              }}
            />
            <div className="link-bench-foot">
              <span className="field-hint">
                {t("addHint")}
                {mode !== "auto" ? ` · ${t(labelKey(activeMode.hintKey))}` : ""}
              </span>
              <span className="link-bench-keys" title={t("quickPasteTitle")}>
                <kbd className="kbd">Ctrl V</kbd>
                <span className="kbd-sep">/</span>
                <kbd className="kbd">Ctrl Shift V</kbd>
              </span>
            </div>
          </div>

          <div className="composer-side">
            <div className="hero-actions">
              <button
                type="button"
                className="btn primary hero-download"
                onClick={() => void add()}
                disabled={busy || !urls.trim()}
              >
                <Icon name="download" size={17} />
                {busy ? t("adding") : t("addButton")}
              </button>
              <button
                type="button"
                className="btn subtle small"
                onClick={() => void inspect()}
                disabled={!firstUrl || previewing}
                title={t("inspectHint")}
              >
                <Icon name="link" size={14} />
                {previewing ? t("probing") : t("probeButton")}
              </button>
            </div>

            <div className="preview">
              {preview ? (
                <>
                  <div className="preview-head">
                    <span
                      className="preview-file"
                      title={preview.fileName || preview.url}
                    >
                      {preview.fileName || hostOf(preview.url)}
                    </span>
                  </div>
                  <strong className="preview-title">
                    {preview.title || preview.fileName || firstUrl}
                  </strong>
                  <dl className="preview-grid">
                    <div>
                      <dt>{t("previewSize")}</dt>
                      <dd dir="ltr">
                        {preview.sizeBytes ? formatBytes(preview.sizeBytes) : "—"}
                      </dd>
                    </div>
                    <div>
                      <dt>{t("previewDuration")}</dt>
                      <dd dir="ltr">{preview.duration || "—"}</dd>
                    </div>
                  </dl>
                </>
              ) : (
                <div className="preview-empty">
                  <span className="preview-icon">
                    <Icon name="link" size={18} />
                  </span>
                  <span>{previewing ? t("probing") : t("previewTitle")}</span>
                </div>
              )}
            </div>
          </div>
        </div>

        <div className="options-row">
          <div className="mode-picker">
            <span className="mode-picker-label">{t("modeLabel")}</span>
            <div
              className="segmented mode-segmented"
              role="group"
              aria-label={t("modeLabel")}
            >
              {MODES.map((entry) => (
                <button
                  key={entry.value}
                  type="button"
                  className={mode === entry.value ? "active" : ""}
                  aria-pressed={mode === entry.value}
                  title={t(labelKey(entry.hintKey))}
                  onClick={() => chooseMode(entry.value)}
                >
                  {t(labelKey(entry.key))}
                </button>
              ))}
            </div>
          </div>

          <Picker
            value={preset}
            options={PRESETS.map((item) => ({
              value: item.value,
              label: t(item.key as Parameters<TFunction>[0]),
            }))}
              onChange={(value) => {
              setPreset(value as Preset);
              setVideoFormatId("");
            }}
            ariaLabel={t("presetLabel")}
          />

          {engine !== "idm" && (
            <>
              {mode !== "audio" &&
                preview &&
                preview.formats.some((fmt) => fmt.kind !== "audio") && (
                <Picker
                  value={videoFormatId}
                  options={[
                    { value: "", label: t("videoPresetOption") },
                    { value: "audio_only", label: t("audioOnlyOption") },
                    ...preview.formats
                      .filter((fmt) => fmt.kind !== "audio")
                      .map((fmt) => ({
                        value: fmt.formatId,
                        label: fmt.filesizeBytes
                          ? `${fmt.label} · ${formatBytes(fmt.filesizeBytes)}`
                          : fmt.label,
                      })),
                  ]}
                  onChange={setVideoFormatId}
                  ariaLabel={t("videoFormatLabel")}
                />
              )}

              {mode !== "mute" && (
                <Picker
                  value={audioFormatId}
                  options={[
                    { value: "", label: t("audioAuto") },
                    { value: "mp3", label: t("audioMp3") },
                    { value: "m4a", label: t("audioM4a") },
                    { value: "opus", label: t("audioOpus") },
                    { value: "flac", label: t("audioFlac") },
                    { value: "wav", label: t("audioWav") },
                    ...(preview?.formats
                      .filter((fmt) => fmt.kind === "audio")
                      .map((fmt) => ({
                        value: fmt.formatId,
                        label: fmt.filesizeBytes
                          ? `${fmt.label} · ${formatBytes(fmt.filesizeBytes)}`
                          : fmt.label,
                      })) ?? []),
                  ]}
                  onChange={setAudioFormatId}
                  ariaLabel={t("audioFormatLabel")}
                />
              )}
            </>
          )}

          <button
            type="button"
            className="advanced-toggle"
            onClick={() => setAdvanced((value) => !value)}
            aria-expanded={advanced}
            aria-controls="composer-advanced"
          >
            <span>{t("advancedOptions")}</span>
            <small>{t("advancedSummaryHint")}</small>
          </button>
        </div>

        {advanced && (
          <>
            <div className="advanced-controls" id="composer-advanced">
              <div className="advanced-field">
                <span className="field-label">{t("engineLabel")}</span>
                <div className="segmented" role="group" aria-label={t("engineLabel")}>
                  {(["auto", "idm", "ytdlp"] as Engine[]).map((value) => (
                    <button
                      key={value}
                      type="button"
                      className={engine === value ? "active" : ""}
                      disabled={value === "idm" && mode !== "auto"}
                      title={value === "idm" && mode !== "auto" ? t("modeNeedsYtdlpHint") : undefined}
                      onClick={() => setEngine(value)}
                    >
                      {value === "auto" ? t("engineAuto") : value === "idm" ? t("engineIdm") : t("engineYtdlp")}
                    </button>
                  ))}
                </div>
              </div>

              <label className="advanced-field">
                <span className="field-label">
                  {t("connectionsLabel")} <b className="range-value">{connections}</b>
                </span>
                <input
                  type="range"
                  min={1}
                  max={16}
                  value={connections}
                  onChange={(event) => setConnections(Number(event.target.value))}
                />
              </label>

              <label className="checkbox">
                <input type="checkbox" checked={allowPlaylist} onChange={(event) => setAllowPlaylist(event.target.checked)} />
                <span>{t("playlistLabel")}</span>
              </label>

              <label className="checkbox">
                <input
                  type="checkbox"
                  checked={downloadSubtitles}
                  onChange={(event) => setDownloadSubtitles(event.target.checked)}
                />
                <span>{t("subtitlesLabel")}</span>
              </label>

              {downloadSubtitles && (
                <label className="advanced-field">
                  <span className="field-label">{t("subtitleLangsLabel")}</span>
                  <input
                    className="text-input small-input"
                    value={subtitleLangs}
                    onChange={(event) => setSubtitleLangs(event.target.value)}
                    placeholder="en,ar"
                    title={t("subtitleLangsHint")}
                  />
                </label>
              )}

              <label className="checkbox">
                <input
                  type="checkbox"
                  checked={archiveEnabled}
                  onChange={(event) => setArchiveEnabled(event.target.checked)}
                />
                <span>{t("archiveLabel")}</span>
              </label>

              <label className="advanced-field schedule-field">
                <span className="field-label">{t("scheduleLabel")}</span>
                <input
                  type="datetime-local"
                  className="text-input small-input"
                  value={scheduleAt}
                  onChange={(event) => setScheduleAt(event.target.value)}
                  title={t("scheduleHint")}
                />
                {scheduleAt && (
                  <button
                    type="button"
                    className="link-button"
                    onClick={() => setScheduleAt("")}
                  >
                    {t("scheduleClear")}
                  </button>
                )}
              </label>

              <label className="checkbox" title={t("pasteStartsDownloadHint")}>
                <input
                  type="checkbox"
                  checked={settings.pasteStartsDownload}
                  onChange={(event) =>
                    void onSaveSettings({
                      ...settings,
                      pasteStartsDownload: event.target.checked,
                    })
                  }
                />
                <span>{t("pasteStartsDownload")}</span>
              </label>
            </div>

        {archiveEnabled && (
          <div className="archive-panel">
            <div className="archive-panel-head">
              <strong>{t("archivePanelTitle")}</strong>
              <span className="field-hint">{t("archivePanelHint")}</span>
            </div>
            <div className="archive-grid">
              <label className="field">
                <span className="field-label">{t("archiveFormatLabel")}</span>
                <Picker
                  value={archiveFormat}
                  options={ARCHIVE_FORMATS}
                  onChange={(value) => setArchiveFormat(value as ArchiveFormat)}
                  ariaLabel={t("archiveFormatLabel")}
                />
              </label>

              <label className="field">
                <span className="field-label">{t("archiveModeLabel")}</span>
                <Picker
                  value={archiveMode}
                  options={ARCHIVE_MODES.map((entry) => ({
                    value: entry.value,
                    label: t(entry.key as Parameters<TFunction>[0]),
                  }))}
                  onChange={(value) => setArchiveMode(value as ArchiveMode)}
                  ariaLabel={t("archiveModeLabel")}
                />
              </label>

              <label className="field">
                <span className="field-label">{t("archiveLevelLabel")}</span>
                <Picker
                  value={archiveLevel}
                  options={ARCHIVE_LEVELS.map((entry) => ({
                    value: entry.value,
                    label: t(entry.key as Parameters<TFunction>[0]),
                  }))}
                  onChange={(value) => {
                    setArchiveLevelTouched(true);
                    setArchiveLevel(value as ArchiveLevel);
                  }}
                  ariaLabel={t("archiveLevelLabel")}
                />
              </label>

              <label className="field">
                <span className="field-label">{t("archiveNameLabel")}</span>
                <input
                  className="text-input"
                  value={archiveName}
                  onChange={(event) => setArchiveName(event.target.value)}
                  placeholder="batch_%(date)s"
                />
                <span className="field-hint">{t("archiveNameHint")}</span>
              </label>

              <label className="field">
                <span className="field-label">{t("archiveSplitLabel")}</span>
                <input
                  className="text-input"
                  value={archiveSplit}
                  onChange={(event) => setArchiveSplit(event.target.value)}
                  placeholder="2GB"
                />
                <span className="field-hint">{t("archiveSplitHint")}</span>
              </label>

              <label className="field">
                <span className="field-label">{t("archivePasswordLabel")}</span>
                <input
                  className="text-input"
                  type="password"
                  autoComplete="new-password"
                  value={archivePassword}
                  onChange={(event) => setArchivePassword(event.target.value)}
                  disabled={archiveFormat === "targz"}
                />
                <span className="field-hint">
                  {archiveFormat === "targz"
                    ? t("archivePasswordUnsupported")
                    : t("archivePasswordHint")}
                </span>
              </label>
            </div>

            <div className="archive-flags">
              <label className="checkbox">
                <input
                  type="checkbox"
                  checked={archiveDelete}
                  onChange={(event) => setArchiveDelete(event.target.checked)}
                />
                <span>{t("archiveDeleteLabel")}</span>
              </label>
              <span className="field-hint">{t("archiveDeleteHint")}</span>
            </div>

            <div className="archive-tips">
              {smartStore && (
                <p className="archive-tip">
                  {t("archiveSmartStore")}{" "}
                  {archiveLevel !== "store" && (
                    <button
                      type="button"
                      className="archive-tip-action"
                      onClick={() => {
                        setArchiveLevelTouched(false);
                        setArchiveLevel("store");
                      }}
                    >
                      {t("archiveAlreadyCompressed")}
                    </button>
                  )}
                </p>
              )}
              <span className="field-hint">{t("scheduleHint")}</span>
            </div>
          </div>
        )}

            <div className="advanced-grid">
              <div className="field">
                <span className="field-label">{t("templateStyleLabel")}</span>
                <Picker
                  value={templateStyle}
                  options={TEMPLATE_STYLES.map((entry) => ({
                    value: entry.value,
                    label: t(entry.key),
                  }))}
                  onChange={(value) => setTemplateStyle(value as TemplateStyle)}
                  ariaLabel={t("templateStyleLabel")}
                />
                <span className="field-hint">{t("templateStyleHint")}</span>
              </div>
              <label className="field">
                <span className="field-label">
                  {templateStyle === "custom"
                    ? t("templateLabel")
                    : t("templateResolvedLabel")}
                </span>
                <input
                  className="text-input"
                  dir="ltr"
                  value={resolvedTemplate}
                  readOnly={templateStyle !== "custom"}
                  onChange={(event) => setTemplate(event.target.value)}
                />
                <span className="field-hint">{t("templateHint")}</span>
              </label>
              <div className="field filename-preview">
                <span className="field-label">{t("filenamePreviewLabel")}</span>
                <code
                  className="filename-preview-value"
                  dir="ltr"
                  title={filenamePreview}
                >
                  {filenamePreview}
                </code>
                <span className="field-hint">{t("filenamePreviewHint")}</span>
              </div>
              <div className="field">
                <span className="field-label">{t("videoCodecLabel")}</span>
                <Picker
                  value={videoCodec}
                  options={VIDEO_CODECS.map((entry) => ({
                    value: entry.value,
                    label: t(labelKey(entry.key)),
                  }))}
                  onChange={(value) => chooseCodec(value as VideoCodec)}
                  ariaLabel={t("videoCodecLabel")}
                />
                <span className="field-hint">{t("videoCodecHint")}</span>
              </div>
              <div className="field">
                <span className="field-label">{t("videoContainerLabel")}</span>
                <Picker
                  value={videoContainer}
                  options={VIDEO_CONTAINERS.map((entry) => ({
                    value: entry.value,
                    label: t(labelKey(entry.key)),
                  }))}
                  onChange={(value) => chooseContainer(value as VideoContainer)}
                  ariaLabel={t("videoContainerLabel")}
                />
                <span className="field-hint">{t("videoContainerHint")}</span>
              </div>
              <div className="embed-options">
                <div className="embed-option">
                  <label className="checkbox">
                    <input
                      type="checkbox"
                      checked={embedMetadata}
                      onChange={(event) => setEmbedMetadata(event.target.checked)}
                    />
                    <span>{t("embedMetadataLabel")}</span>
                  </label>
                  <span className="field-hint">{t("embedMetadataHint")}</span>
                </div>
                <div className="embed-option">
                  <label className="checkbox">
                    <input
                      type="checkbox"
                      checked={embedThumbnail}
                      onChange={(event) => setEmbedThumbnail(event.target.checked)}
                    />
                    <span>{t("embedThumbnailLabel")}</span>
                  </label>
                  <span className="field-hint">{t("embedThumbnailHint")}</span>
                </div>
              </div>
              <label className="field">
                <span className="field-label">{t("proxyLabel")}</span>
                <input
                  className="text-input"
                  dir="ltr"
                  value={proxy}
                  onChange={(event) => setProxy(event.target.value)}
                  placeholder="socks5://127.0.0.1:1080"
                />
              </label>
              <label className="field">
                <span className="field-label">{t("rateLimitLabel")}</span>
                <input className="text-input" value={rateLimit} onChange={(event) => setRateLimit(event.target.value)} placeholder="2M" />
              </label>
              <label className="field checksum-field">
                <span className="field-label">{t("checksumLabel")}</span>
                <input
                  className="text-input"
                  dir="ltr"
                  value={expectedChecksum}
                  onChange={(event) => setExpectedChecksum(event.target.value)}
                  placeholder="64, 40 or 32 hex characters"
                  spellCheck={false}
                  autoComplete="off"
                />
                <span
                  className={checksumHint.valid ? "field-hint" : "field-hint field-hint-error"}
                  role={checksumHint.valid ? undefined : "alert"}
                >
                  {t(checksumHint.key)}
                </span>
              </label>
              <div className="field">
                <span className="field-label">{t("checksumAlgorithmLabel")}</span>
                <Picker
                  value={checksumAlgorithm}
                  options={CHECKSUM_ALGORITHMS.map((entry) => ({
                    value: entry.value,
                    label: t(entry.key),
                  }))}
                  onChange={(value) => setChecksumAlgorithm(value as ChecksumAlgorithm)}
                  ariaLabel={t("checksumAlgorithmLabel")}
                />
              </div>
              <div className="field">
                <span className="field-label">{t("trimLabel")}</span>
                <div className="trim-row">
                  <input className="text-input" value={trimStart} onChange={(event) => setTrimStart(event.target.value)} placeholder="00:00:10" aria-label={t("trimStartLabel")} />
                  <input className="text-input" value={trimEnd} onChange={(event) => setTrimEnd(event.target.value)} placeholder="00:01:00" aria-label={t("trimEndLabel")} />
                </div>
                <span className="field-hint">{t("trimHint")}</span>
              </div>
            </div>
          </>
        )}
      </section>

      <section className="queue">
        <header className="queue-head">
          <div className="filter-tabs" role="group" aria-label={t("sectionQueue")}>
            {(["all", "queued", "active", "done"] as QueueFilter[]).map((value) => (
              <button
                key={value}
                type="button"
                className={queueFilter === value ? "active" : ""}
                aria-pressed={queueFilter === value}
                onClick={() => onQueueFilterChange(value)}
              >
                {value === "all"
                  ? t("filterAll")
                  : value === "queued"
                    ? t("filterQueued")
                    : value === "active"
                      ? t("filterActive")
                      : t("filterDone")}
              </button>
            ))}
          </div>
          <div className="queue-summary">
            <QueueSpeedTotal />
            <button type="button" className="btn subtle small" onClick={() => void act(api.pauseAll)}>
              {t("pauseAll")}
            </button>
            <button type="button" className="btn subtle small" onClick={() => void act(api.resumeAll)}>
              {t("resumeAll")}
            </button>
            <button type="button" className="btn subtle small" onClick={() => setConfirmClearFinished(true)}>
              {t("clearFinished")}
            </button>
          </div>
        </header>

        {filtered.length === 0 && pendingRows.length === 0 ? (
          <div className="empty card">
            <Icon name="download" size={26} />
            <p>
              {queueFilter === "done"
                ? t("queueDoneEmpty")
                : queueFilter === "queued"
                  ? t("queueQueuedEmpty")
                  : queueFilter === "active"
                    ? t("queueActiveEmpty")
                    : t("queueEmpty")}
            </p>
          </div>
        ) : (
          <ul
            className="queue-list"
            ref={listRef}
            data-total={totalRows}
            style={{ height: virtualizer.getTotalSize() }}
            onFocusCapture={handleFocus}
            onBlurCapture={handleBlur}
          >
            {virtualizer.getVirtualItems().map((virtualRow) => {
              const index = virtualRow.index;
              const translateY = virtualRow.start - scrollMargin;
              if (index < pendingRows.length) {
                const row = pendingRows[index];
                return (
                  <li
                    key={`pending-${row.id}`}
                    ref={virtualizer.measureElement}
                    data-index={index}
                    aria-posinset={index + 1}
                    aria-setsize={totalRows}
                    className="download-card card queued preparing"
                    style={{ transform: `translateY(${translateY}px)` }}
                  >
                    <div className="download-thumb">
                      <span className="thumb-fallback cat-other">
                        <Icon name="link" size={20} />
                      </span>
                    </div>
                    <div className="download-body">
                      <div className="download-top">
                        <div className="download-titles">
                          <strong className="mono" dir="ltr" title={row.url}>
                            {row.url}
                          </strong>
                          <span className="muted small">{hostOf(row.url)}</span>
                        </div>
                        <div className="download-meta">
                          <span className="row-category">{t("categoryFile")}</span>
                          <StatusPill t={t} status="queued" />
                        </div>
                      </div>
                      <div className="progress-row">
                        <div className="preparing-bar" aria-hidden="true" />
                        <span className="progress-value" aria-hidden="true" />
                      </div>
                      <div className="download-stats">
                        <span>{t("statusPreparingLink")}</span>
                      </div>
                    </div>
                  </li>
                );
              }
              const item = filtered[index - pendingRows.length];
              if (!item) return null;
              const job = jobForItem(item, archiveJobs);
              const canPackNow =
                item.archiveState === "" &&
                item.batchId !== "" &&
                job === undefined &&
                (item.groupId
                  ? completedGroups.groups.has(item.groupId)
                  : completedGroups.batches.has(item.batchId));
              const rowMenuOpen = menuFor === item.id;
              return (
                <DownloadRow
                  key={item.id}
                  item={item}
                  index={index}
                  total={totalRows}
                  measureRef={virtualizer.measureElement}
                  translateY={translateY}
                  t={t}
                  job={job}
                  canPackNow={canPackNow}
                  menuOpen={rowMenuOpen}
                  menuUp={rowMenuOpen ? menuUp : false}
                  onToggleMenu={toggleMenu}
                  onCloseMenu={closeMenu}
                  onPause={pauseRow}
                  onResume={resumeRow}
                  onRetry={retryRow}
                  onRestart={restartRow}
                  onEditLinks={editLinksRow}
                  onRemove={removeRow}
                  onPlay={onPlay}
                  onCopy={copy}
                  onPackNow={packNowRow}
                  onCancelArchive={cancelArchiveRow}
                  onOpenFile={openFileRow}
                  onReveal={revealRow}
                  onOpenPath={openPathRow}
                  onRevealPath={revealPathRow}
                />
              );
            })}
          </ul>
        )}
      </section>

      <div className="footnote" role="note">
        <span className="footnote-icon" aria-hidden="true">
          <Icon name="info" size={14} />
        </span>
        <span>{t("dlpNote")}</span>
      </div>
        </div>

        <aside className="downloads-rail" aria-label={t("railOverview")}>
          {disk && (
            <section className="rail-card card rail-storage">
              <div className="rail-storage-row">
                <div className="rail-storage-copy">
                  <span className="rail-label">{t("railStorageLabel")}</span>
                  <strong className="rail-storage-value" dir="ltr">
                    {formatBytes(diskUsed)} / {formatBytes(disk.totalBytes)}
                  </strong>
                </div>
                <div
                  className="storage-ring"
                  role="img"
                  aria-label={`${t("railStorageLabel")}: ${diskPercent}%`}
                >
                  <svg viewBox="0 0 64 64" aria-hidden="true">
                    <circle
                      className="storage-ring-track"
                      cx="32"
                      cy="32"
                      r={ringRadius}
                    />
                    <circle
                      className="storage-ring-fill"
                      cx="32"
                      cy="32"
                      r={ringRadius}
                      strokeDasharray={ringCircumference}
                      strokeDashoffset={ringOffset}
                    />
                  </svg>
                  <span className="storage-ring-value" dir="ltr">
                    {diskPercent}%
                  </span>
                </div>
              </div>
              <div className="storage-meter" aria-hidden="true">
                <span style={{ width: `${diskPercent}%` }} />
              </div>
              <button
                type="button"
                className="rail-manage"
                onClick={() => {
                  if (demoPreview()) {
                    notify(
                      "info",
                      `${t("railManageStorage")} · ${settings.downloadDir}`,
                    );
                    return;
                  }
                  void act(() => api.revealPath(settings.downloadDir));
                }}
              >
                <Icon name="folder" size={13} />
                <span>{t("railManageStorage")}</span>
                <svg
                  className="rail-manage-arrow"
                  viewBox="0 0 12 12"
                  width="11"
                  height="11"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="1.5"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  aria-hidden="true"
                >
                  <path d="M2 6h8M6.5 2.5 10 6l-3.5 3.5" />
                </svg>
              </button>
            </section>
          )}

          <section className="rail-card card rail-cta">
            <span className="rail-cta-mark" aria-hidden="true">
              &ldquo;
            </span>
            <div>
              <p className="rail-cta-title">{t("railCtaTitle")}</p>
              <p className="rail-cta-body">{t("railCtaBody")}</p>
            </div>
            <button
              type="button"
              className="btn primary small"
              onClick={focusComposer}
            >
              <Icon name="plus" size={14} />
              {t("addButton")}
            </button>
          </section>

          <RailConnections t={t} />
        </aside>
      </div>

      {editLinksFor && (
        <LinksModal
          t={t}
          item={editLinksFor}
          onClose={() => setEditLinksFor(null)}
          onSaved={() => {
            setEditLinksFor(null);
            notify("success", t("linksSaved"));
            onChanged();
          }}
        />
      )}

      {pendingRemove && (
        <ConfirmDialog
          title={t("confirmTitle")}
          body={t("confirmRemoveBody")}
          confirmLabel={t("confirmDelete")}
          cancelLabel={t("confirmKeep")}
          destructive
          onCancel={() => setPendingRemove(null)}
          onConfirm={() => {
            const id = pendingRemove.id;
            setPendingRemove(null);
            void act(() => api.removeDownload(id));
          }}
        />
      )}

      {pendingRestart && (
        <ConfirmDialog
          title={t("confirmTitle")}
          body={t("confirmRestartBody")}
          confirmLabel={t("restartFromZero")}
          cancelLabel={t("confirmKeep")}
          destructive
          onCancel={() => setPendingRestart(null)}
          onConfirm={() => {
            const id = pendingRestart.id;
            setPendingRestart(null);
            void act(() => api.restartDownload(id));
          }}
        />
      )}

      {dragActive && (
        <div className="drop-overlay">
          <div className="drop-card">
            <Icon name="download" size={28} />
            <strong>{t("dropHint")}</strong>
          </div>
        </div>
      )}

      {confirmClearFinished && (
        <ConfirmDialog
          title={t("confirmTitle")}
          body={t("confirmClearFinishedBody")}
          confirmLabel={t("confirmDelete")}
          cancelLabel={t("confirmKeep")}
          destructive
          onCancel={() => setConfirmClearFinished(false)}
          onConfirm={() => {
            setConfirmClearFinished(false);
            void act(api.clearFinished);
          }}
        />
      )}
    </div>
  );

}
