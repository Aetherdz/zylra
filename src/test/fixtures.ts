import type {
  ArchiveJob,
  DownloadItem,
  DownloadStatus,
  DownloadTelemetry,
  HistoryItem,
  Telemetry,
  TelemetryItem,
} from "../types";

export function telemetry(overrides: Partial<DownloadTelemetry> = {}): DownloadTelemetry {
  return {
    id: 1,
    downloadedBytes: 0,
    totalBytes: 0,
    percent: 0,
    speedBps: 0,
    eta: "",
    connectionsActive: 0,
    fragmentIndex: null,
    fragmentCount: null,
    ...overrides,
  };
}

export function telemetryItem(overrides: Partial<TelemetryItem> = {}): TelemetryItem {
  return {
    id: 1,
    speedBps: 0,
    downloadedBytes: 0,
    totalBytes: 0,
    connections: 0,
    ...overrides,
  };
}

export function totals(overrides: Partial<Telemetry> = {}): Telemetry {
  return {
    totalSpeedBps: 0,
    activeCount: 0,
    downloadedBytes: 0,
    totalBytes: 0,
    items: [],
    ...overrides,
  };
}

export const EMPTY_TOTALS: Telemetry = totals();

export function queueItem(overrides: Partial<DownloadItem> = {}): DownloadItem {
  return {
    id: 1,
    url: "https://example.com/file.zip",
    title: "file.zip",
    extractor: "example.com",
    videoId: "",
    status: "queued",
    progress: 0,
    speed: "",
    eta: "",
    fragmentIndex: null,
    fragmentCount: null,
    filePath: "",
    error: "",
    preset: "best",
    createdAt: 0,
    updatedAt: 0,
    retryCount: 0,
    engine: "idm",
    thumbnailUrl: "",
    totalBytes: 100,
    downloadedBytes: 0,
    connections: 0,
    speedBps: 0,
    category: "Programs",
    allowPlaylist: false,
    downloadSubtitles: false,
    subtitleLangs: "",
    videoFormatId: "",
    audioFormatId: "",
    batchId: "",
    groupId: "",
    playlistTitle: "",
    archiveState: "",
    archivePath: "",
    notBefore: 0,
    scheduled: false,
    errorCode: "",
    mirrors: [],
    verifiedChecksum: "",
    ...overrides,
  };
}

export function queueItemWithStatus(
  id: number,
  status: DownloadStatus,
  overrides: Partial<DownloadItem> = {},
): DownloadItem {
  return queueItem({ id, status, ...overrides });
}

export function historyItem(overrides: Partial<HistoryItem> = {}): HistoryItem {
  return {
    id: 1,
    url: "https://example.com/clip.mp4",
    title: "clip",
    extractor: "example.com",
    videoId: "",
    filePath: "/home/user/Downloads/clip.mp4",
    completedAt: 1_700_000_000,
    thumbnailUrl: "",
    ...overrides,
  };
}

export function archiveJob(overrides: Partial<ArchiveJob> = {}): ArchiveJob {
  return {
    id: 1,
    batchId: "batch-1",
    groupId: "",
    name: "batch_1.zip",
    format: "zip",
    state: "queued",
    progress: 0,
    totalBytes: 0,
    doneBytes: 0,
    entryCount: 0,
    path: "",
    error: "",
    failures: [],
    createdAt: 0,
    updatedAt: 0,
    ...overrides,
  };
}
