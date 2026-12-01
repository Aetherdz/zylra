export type Language = "en" | "ar";

export type Preset = "best" | "audio" | "720p" | "1080p";

export type SponsorBlockMode = "mark" | "remove";

export type DownloadStatus =
  | "queued"
  | "downloading"
  | "paused"
  | "completed"
  | "error"
  | "canceled";

export interface Settings {
  downloadDir: string;
  language: Language;
  preset: Preset;
  template: string;
  concurrentFragments: number;
  sponsorblockEnabled: boolean;
  sponsorblockMode: SponsorBlockMode;
  sponsorblockCategories: string;
  proxy: string;
  rateLimit: string;
}

export interface DownloadOptions {
  downloadDir: string;
  preset: Preset;
  template: string;
  concurrentFragments: number;
  sponsorblockEnabled: boolean;
  sponsorblockMode: SponsorBlockMode;
  sponsorblockCategories: string;
  trimStart: string;
  trimEnd: string;
  proxy: string;
  rateLimit: string;
}

export interface DownloadItem {
  id: number;
  url: string;
  title: string;
  extractor: string;
  videoId: string;
  status: DownloadStatus;
  progress: number;
  speed: string;
  eta: string;
  fragmentIndex: number | null;
  fragmentCount: number | null;
  filePath: string;
  error: string;
  preset: string;
  createdAt: number;
  updatedAt: number;
  retryCount: number;
}

export interface AddResult {
  url: string;
  status: "added" | "duplicate" | "invalid";
  message: string;
  id: number | null;
}

export interface AddSummary {
  added: number;
  duplicates: number;
  invalid: number;
  results: AddResult[];
}

export interface HistoryItem {
  id: number;
  url: string;
  title: string;
  extractor: string;
  videoId: string;
  filePath: string;
  completedAt: number;
}

export interface ToolInfo {
  name: string;
  found: boolean;
  path: string | null;
  version: string | null;
}

export interface BinariesReport {
  ytDlp: ToolInfo;
  ffmpeg: ToolInfo;
  deno: ToolInfo;
  managedYtDlpPath: string;
}

export interface UpdateCheck {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseUrl: string;
  assetName: string;
}

export interface UpdateResult {
  updated: boolean;
  version: string;
  path: string;
  backupPath: string;
  message: string;
}

export interface RuntimeInfo {
  appDataDir: string;
  managedYtDlpPath: string;
  defaultDownloadDir: string;
}

export interface AppError {
  message: string;
}
