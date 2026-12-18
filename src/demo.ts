import type {
  Accent,
  ArchiveJob,
  DownloadItem,
  DownloadTelemetry,
  HistoryItem,
  Language,
  SegmentTelemetry,
  Settings,
  Telemetry,
  Theme,
} from "./types";

const GB = 1024 ** 3;
const MB = 1024 ** 2;

function segments(id: number, ratio: number, active = 4): SegmentTelemetry[] {
  const count = 8;
  const span = Math.floor((7.9 * GB) / count);
  return Array.from({ length: count }, (_, index) => {
    const start = index * span;
    const end = start + span - 1;
    const skew = 0.82 + ((index * 37) % 31) / 100;
    const downloaded = Math.min(span, Math.floor(span * Math.min(1, ratio * skew)));
    return {
      id,
      index,
      start,
      end,
      downloaded,
      active: index < active,
    } as SegmentTelemetry;
  });
}

const now = () => Math.floor(Date.now() / 1000);

/** Offline poster used by the demo snapshot where a real metadata thumbnail would sit. */
function previewThumb(from: string, to: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs><rect width="320" height="180" fill="url(#g)"/><circle cx="268" cy="28" r="72" fill="rgba(255,255,255,.09)"/><circle cx="42" cy="162" r="64" fill="rgba(0,0,0,.16)"/><circle cx="160" cy="90" r="31" fill="rgba(0,0,0,.36)"/><path d="M150 71l32 19-32 19z" fill="#fff"/></svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
}

function queueItems(): DownloadItem[] {
  const base = {
    videoId: "",
    fragmentIndex: null,
    fragmentCount: null,
    error: "",
    errorCode: "",
    retryCount: 0,
    allowPlaylist: false,
    downloadSubtitles: false,
    subtitleLangs: "",
    videoFormatId: "",
    audioFormatId: "",
    thumbnailUrl: "",
    batchId: "demo-batch",
    groupId: "demo-batch.1",
    playlistTitle: "",
    archiveState: "" as const,
    archivePath: "",
    notBefore: 0,
    scheduled: false,
  };
  return [
    {
      ...base,
      id: 1,
      url: "https://releases.ubuntu.com/24.04/ubuntu-24.04-desktop-amd64.iso",
      title: "ubuntu-24.04-desktop-amd64.iso",
      extractor: "releases.ubuntu.com",
      status: "downloading",
      progress: 0.68,
      speed: "38.4 MB/s",
      eta: "00:42",
      filePath: "",
      preset: "best",
      createdAt: now() - 320,
      updatedAt: now(),
      engine: "idm",
      totalBytes: Math.floor(7.9 * GB),
      downloadedBytes: Math.floor(7.9 * GB * 0.68),
      connections: 8,
      speedBps: 40_265_318,
      category: "Programs",
    },
    {
      ...base,
      id: 2,
      url: "https://www.youtube.com/watch?v=zylra",
      title: "Building a calm download manager",
      extractor: "youtube",
      videoId: "zylra",
      status: "downloading",
      progress: 0.41,
      speed: "4.4 MB/s",
      eta: "01:08",
      filePath: "",
      preset: "1080p",
      createdAt: now() - 210,
      updatedAt: now(),
      engine: "ytdlp",
      totalBytes: 485 * MB,
      downloadedBytes: Math.floor(485 * MB * 0.41),
      connections: 4,
      speedBps: 4_613_734,
      category: "Videos",
      fragmentIndex: 214,
      fragmentCount: 520,
      downloadSubtitles: true,
      subtitleLangs: "en,ar",
      thumbnailUrl: previewThumb("#e0558d", "#2c1836"),
    },
    {
      ...base,
      id: 3,
      url: "https://files.example.com/design-system.fig",
      title: "design-system.fig",
      extractor: "files.example.com",
      status: "completed",
      progress: 1,
      speed: "",
      eta: "",
      filePath: "/home/user/Downloads/design-system.fig",
      preset: "best",
      createdAt: now() - 1800,
      updatedAt: now() - 1740,
      engine: "idm",
      totalBytes: 24 * MB,
      downloadedBytes: 24 * MB,
      connections: 8,
      speedBps: 0,
      category: "Documents",
    },
    {
      ...base,
      id: 4,
      url: "https://www.youtube.com/watch?v=live-session",
      title: "Live session — 1979, remastered",
      extractor: "youtube",
      videoId: "live-session",
      status: "paused",
      progress: 0.58,
      speed: "",
      eta: "",
      filePath: "",
      preset: "audio_flac",
      createdAt: now() - 900,
      updatedAt: now() - 640,
      engine: "ytdlp",
      totalBytes: 92 * MB,
      downloadedBytes: Math.floor(92 * MB * 0.58),
      connections: 4,
      speedBps: 0,
      category: "Audio",
    },
    {
      ...base,
      id: 5,
      url: "https://files.example.com/figma-2026-ui-kit.zip",
      title: "figma-2026-ui-kit.zip",
      extractor: "files.example.com",
      status: "queued",
      progress: 0,
      speed: "",
      eta: "",
      filePath: "",
      preset: "best",
      createdAt: now() - 60,
      updatedAt: now() - 60,
      engine: "idm",
      totalBytes: 312 * MB,
      downloadedBytes: 0,
      connections: 0,
      speedBps: 0,
      category: "Compressed",
    },
    {
      ...base,
      id: 6,
      url: "https://www.youtube.com/watch?v=preparing",
      title: "A live session from the archive",
      extractor: "youtube",
      videoId: "preparing",
      status: "downloading",
      progress: 0,
      speed: "",
      eta: "",
      filePath: "",
      preset: "best",
      createdAt: now() - 10,
      updatedAt: now(),
      engine: "ytdlp",
      totalBytes: 0,
      downloadedBytes: 0,
      connections: 0,
      speedBps: 0,
      category: "Videos",
    },
  ];
}

function historyItems(): HistoryItem[] {
  return [
    {
      id: 11,
      url: "https://files.example.com/design-system.fig",
      title: "design-system.fig",
      extractor: "files.example.com",
      videoId: "",
      filePath: "/home/user/Downloads/design-system.fig",
      completedAt: now() - 1740,
      thumbnailUrl: "",
    },
    {
      id: 12,
      url: "https://www.youtube.com/watch?v=studio-tour",
      title: "Studio tour — building the interface",
      extractor: "youtube",
      videoId: "studio-tour",
      filePath: "/home/user/Downloads/Studio tour.mp4",
      completedAt: now() - 5400,
      thumbnailUrl: previewThumb("#d64f86", "#211434"),
    },
    {
      id: 13,
      url: "https://releases.ubuntu.com/23.10/ubuntu-23.10-live-server-amd64.iso",
      title: "ubuntu-23.10-live-server-amd64.iso",
      extractor: "releases.ubuntu.com",
      videoId: "",
      filePath: "/home/user/Downloads/ubuntu-23.10-live-server-amd64.iso",
      completedAt: now() - 86_400,
      thumbnailUrl: "",
    },
  ];
}

export interface DemoSnapshot {
  settings: Settings;
  queue: DownloadItem[];
  history: HistoryItem[];
  telemetry: Telemetry;
  progress: Record<number, DownloadTelemetry>;
  sparklines: Record<number, number[]>;
  archiveJobs: ArchiveJob[];
  language: Language;
  theme: Theme;
  accent: Accent;
}

function wave(seed: number, length = 40, peak: number): number[] {
  return Array.from({ length }, (_, index) => {
    const phase = (index + seed) / 3.1;
    const value = 0.5 + Math.sin(phase) * 0.28 + Math.sin(phase * 2.7 + seed) * 0.16;
    return Math.max(0, Math.round(peak * value));
  });
}

export function demoSnapshot(options?: {
  language?: Language;
  theme?: Theme;
  accent?: Accent;
}): DemoSnapshot {
  const queue = queueItems();
  const active = queue.filter((item) => item.status === "downloading");
  const totalBytes = queue.reduce((sum, item) => sum + item.totalBytes, 0);
  const downloadedBytes = queue.reduce((sum, item) => sum + item.downloadedBytes, 0);

  return {
    settings: {
      downloadDir: "/home/user/Downloads",
      language: options?.language ?? "en",
      preset: "best",
      template: "%(title)s [%(id)s].%(ext)s",
      concurrentFragments: 16,
      sponsorblockEnabled: false,
      sponsorblockMode: "mark",
      sponsorblockCategories: "sponsor,selfpromo,interaction",
      proxy: "",
      rateLimit: "",
      theme: options?.theme ?? "light",
      accent: options?.accent ?? "amber",
      density: "comfortable",
      maxConcurrentDownloads: 3,
      idmConnections: 12,
      smartCategories: true,
      turtleMode: false,
      turtleRateLimit: "256K",
      minimizeToTray: false,
      runInBackground: true,
      notifyOnComplete: true,
      autoCheckAppUpdates: true,
      autoInstallTools: true,
      autoUpdateTools: true,
      archiveDefaultFormat: "zip",
      archiveDefaultMode: "batch",
      archiveDefaultLevel: "fast",
      archiveDeleteOriginals: false,
      archiveNameTemplate: "batch_%(date)s",
      archiveSplitSize: "",
      archiveVerify: true,
      videoCodec: "auto",
      videoContainer: "auto",
      templateStyle: "classic",
      embedMetadata: false,
      embedThumbnail: false,
      pasteStartsDownload: false,
      siteProfiles: JSON.stringify([
        {
          id: "demo-youtube",
          host: "youtube.com",
          preset: "1080p",
          engine: "ytdlp",
          connections: 12,
          downloadDir: "/home/user/Downloads",
          compress: false,
          format: "zip",
          level: "fast",
          deleteOriginals: false,
        },
      ]),
    },
    queue,
    history: historyItems(),
    telemetry: {
      totalSpeedBps: active.reduce((sum, item) => sum + item.speedBps, 0),
      activeCount: active.length,
      downloadedBytes,
      totalBytes,
      items: queue
        .filter((item) => item.speedBps > 0)
        .map((item) => ({
          id: item.id,
          speedBps: item.speedBps,
          downloadedBytes: item.downloadedBytes,
          totalBytes: item.totalBytes,
          connections: item.connections,
        })),
    },
    progress: {
      1: {
        id: 1,
        downloadedBytes: Math.floor(7.9 * GB * 0.68),
        totalBytes: Math.floor(7.9 * GB),
        speedBps: 40_265_318,
        connectionsActive: 8,
        segments: segments(1, 0.68),
      },
      2: {
        id: 2,
        downloadedBytes: Math.floor(485 * MB * 0.41),
        totalBytes: 485 * MB,
        speedBps: 4_613_734,
        connectionsActive: 4,
        segments: [],
      },
    },
    sparklines: {
      1: wave(3, 40, 44_000_000),
      2: wave(9, 40, 5_200_000),
    },
    archiveJobs: [
      {
        id: 1,
        batchId: "demo-batch",
        groupId: "demo-batch.1",
        name: "batch_2026-12-09.zip",
        format: "zip",
        state: "running",
        progress: 62,
        totalBytes: 3_400 * MB,
        doneBytes: 2_108 * MB,
        entryCount: 4,
        path: "",
        error: "",
        failures: [],
        createdAt: now() - 120,
        updatedAt: now(),
      },
    ],
    language: options?.language ?? "en",
    theme: options?.theme ?? "light",
    accent: options?.accent ?? "amber",
  };
}
