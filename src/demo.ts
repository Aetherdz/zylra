import type {
  Accent,
  ArchiveJob,
  DownloadItem,
  DownloadTelemetry,
  HistoryItem,
  Language,
  Settings,
  Telemetry,
  Theme,
} from "./types";

const GB = 1024 ** 3;
const MB = 1024 ** 2;

const now = () => Math.floor(Date.now() / 1000);

function queueItems(): DownloadItem[] {
  const base = {
    videoId: "",
    fragmentIndex: null,
    fragmentCount: null,
    error: "",
    errorCode: "",
    mirrors: [] as string[],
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
      url: "https://www.youtube.com/watch?v=calm-download-manager",
      title: "Building a calm download manager",
      extractor: "youtube",
      videoId: "calm-download-manager",
      status: "downloading",
      progress: 0.41,
      speed: "4.40 MB/s",
      eta: "01:08",
      filePath: "",
      preset: "1080p",
      createdAt: now() - 210,
      updatedAt: now(),
      engine: "ytdlp",
      totalBytes: 483 * MB,
      downloadedBytes: 199 * MB,
      connections: 4,
      speedBps: 4_613_734,
      category: "Videos",
      fragmentIndex: 214,
      fragmentCount: 520,
      downloadSubtitles: true,
      subtitleLangs: "en,ar",
    },
    {
      ...base,
      id: 3,
      url: "https://files.zylra.dev/design-system.fig",
      title: "design-system.fig",
      extractor: "files.zylra.dev",
      status: "queued",
      progress: 0,
      speed: "",
      eta: "",
      filePath: "",
      preset: "best",
      createdAt: now() - 60,
      updatedAt: now() - 60,
      engine: "idm",
      totalBytes: 24 * MB,
      downloadedBytes: 0,
      connections: 0,
      speedBps: 0,
      category: "Documents",
    },
  ];
}

/** Offline poster used by the demo snapshot where a real metadata thumbnail would sit. */
function previewThumb(from: string, to: string): string {
  const svg = `<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 320 180"><defs><linearGradient id="g" x1="0" y1="0" x2="1" y2="1"><stop offset="0" stop-color="${from}"/><stop offset="1" stop-color="${to}"/></linearGradient></defs><rect width="320" height="180" fill="url(#g)"/><circle cx="268" cy="28" r="72" fill="rgba(255,255,255,.09)"/><circle cx="42" cy="162" r="64" fill="rgba(0,0,0,.16)"/><circle cx="160" cy="90" r="31" fill="rgba(0,0,0,.36)"/><path d="M150 71l32 19-32 19z" fill="#fff"/></svg>`;
  return `data:image/svg+xml;utf8,${encodeURIComponent(svg)}`;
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

/** A gently rising trace with two soft humps, close to the reference curves. */
function wave(seed: number, length = 40, peak: number): number[] {
  const shift = ((seed % 5) - 2) * 0.018;
  return Array.from({ length }, (_, index) => {
    const x = index / (length - 1);
    const rise = 0.26 + 0.62 * Math.pow(x, 1.35);
    const hump1 = 0.12 * Math.exp(-((x - (0.31 + shift)) ** 2) / 0.008);
    const hump2 = 0.16 * Math.exp(-((x - (0.62 + shift)) ** 2) / 0.012);
    const dip = -0.055 * Math.exp(-((x - (0.46 + shift)) ** 2) / 0.004);
    const value = Math.min(1, Math.max(0.06, rise + hump1 + hump2 + dip));
    return Math.round(peak * value);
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
      theme: options?.theme ?? "dark",
      accent: options?.accent ?? "coral",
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
      clipboardWatch: false,
      memorySavingMode: true,
      cookiesFromBrowser: "",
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
        percent: 68,
        speedBps: 40_265_318,
        eta: "00:42",
        connectionsActive: 8,
        fragmentIndex: null,
        fragmentCount: null,
      },
      2: {
        id: 2,
        downloadedBytes: 199 * MB,
        totalBytes: 483 * MB,
        percent: 41,
        speedBps: 4_613_734,
        eta: "01:08",
        connectionsActive: 4,
        fragmentIndex: null,
        fragmentCount: null,
      },
    },
    sparklines: {
      1: wave(3, 40, 44_000_000),
      2: wave(9, 40, 5_200_000),
    },
    archiveJobs: [],
    language: options?.language ?? "en",
    theme: options?.theme ?? "dark",
    accent: options?.accent ?? "coral",
  };
}
