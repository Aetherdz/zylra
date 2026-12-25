import { isTauri } from "../../api";
import { inferChecksumAlgorithm } from "../../checksum";
import type { TFunction, TranslationKey } from "../../i18n";
import type {
  ArchiveFormat,
  ArchiveJob,
  ArchiveLevel,
  ArchiveMode,
  ChecksumAlgorithm,
  DiskUsage,
  DownloadItem,
  DownloadMode,
  Preset,
  SiteProfile,
  VideoCodec,
  VideoContainer,
} from "../../types";

/** Sidebar status chips collapse back to "all" when pressed twice. */
export type QueueFilter = "all" | "queued" | "active" | "done";

export const CHECKSUM_ALGORITHMS: { value: ChecksumAlgorithm; key: TranslationKey }[] = [
  { value: "auto", key: "checksumAuto" },
  { value: "sha256", key: "checksumSha256" },
  { value: "sha1", key: "checksumSha1" },
  { value: "md5", key: "checksumMd5" },
];

export function checksumAlgorithmLabel(t: TFunction, digest: string): string {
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

export type Notify = (
  kind: "info" | "error" | "success",
  text: string,
  action?: { label: string; onClick: () => void },
) => void;

// The hosted demo starts with a ready-to-go list so the primary action shows
// at full strength instead of sitting disabled and washed out.
export const DEMO_URLS = [
  "https://releases.ubuntu.com/24.04/ubuntu-24.04.iso",
  "https://www.youtube.com/watch?v=calm-download-manager",
].join("\n");

// Mirrors the reference preview: about two thirds of a 256 GB volume in use.
export const DEMO_DISK_TOTAL = 256 * 1024 ** 3;
export const DEMO_DISK: DiskUsage = {
  totalBytes: DEMO_DISK_TOTAL,
  availableBytes: Math.round(DEMO_DISK_TOTAL * 0.32),
};

export function demoPreview(): boolean {
  if (isTauri || typeof window === "undefined") return false;
  return new URLSearchParams(window.location.search).has("demo");
}

export const MODES: { value: DownloadMode; key: string; hintKey: string }[] = [
  { value: "auto", key: "modeAuto", hintKey: "modeAutoHint" },
  { value: "audio", key: "modeAudio", hintKey: "modeAudioHint" },
  { value: "mute", key: "modeMute", hintKey: "modeMuteHint" },
];

export const VIDEO_CODECS: { value: VideoCodec; key: string }[] = [
  { value: "auto", key: "videoCodecAuto" },
  { value: "h264", key: "videoCodecH264" },
  { value: "av1", key: "videoCodecAv1" },
];

export const VIDEO_CONTAINERS: { value: VideoContainer; key: string }[] = [
  { value: "auto", key: "videoContainerAuto" },
  { value: "mp4", key: "videoContainerMp4" },
  { value: "mkv", key: "videoContainerMkv" },
  { value: "webm", key: "videoContainerWebm" },
];

/** A paste auto-starts only when the clipboard is exactly one http(s) link. */

export function labelKey(key: string): Parameters<TFunction>[0] {
  return key as Parameters<TFunction>[0];
}

export const PRESETS: { value: Preset; key: string }[] = [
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

export const PLAYABLE_RE = /\.(mp4|m4v|webm|mov|mkv|avi|flv|ts|mp3|m4a|aac|ogg|opus|flac|wav)$/i;

export const ALREADY_COMPRESSED_RE =
  /\.(mp4|m4v|mkv|webm|mov|avi|flv|ts|mp3|m4a|aac|ogg|opus|flac|wav|zip|7z|rar|gz|xz|bz2|zst|jpe?g|png|gif|webp|avif)$/i;

export const ARCHIVE_FORMATS: { value: ArchiveFormat; label: string }[] = [
  { value: "zip", label: "ZIP" },
  { value: "sevenz", label: "7z" },
  { value: "targz", label: "tar.gz" },
];

export const ARCHIVE_LEVELS: { value: ArchiveLevel; key: string }[] = [
  { value: "store", key: "archiveLevelStore" },
  { value: "fast", key: "archiveLevelFast" },
  { value: "normal", key: "archiveLevelNormal" },
  { value: "maximum", key: "archiveLevelMaximum" },
];

export const ARCHIVE_MODES: { value: ArchiveMode; key: string }[] = [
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

export function archiveStateLabel(t: TFunction, state: string): string | null {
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

export function categoryLabel(t: TFunction, category: string): string {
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
