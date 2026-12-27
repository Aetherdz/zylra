export type Language = "en" | "ar" | "ru" | "zh-CN" | "fr" | "hi";

export type Theme = "dark" | "light" | "system";

export type Density = "comfortable" | "compact";

export type Accent = "coral";

export type Engine = "auto" | "idm" | "ytdlp";

export type ChecksumAlgorithm = "auto" | "sha256" | "sha1" | "md5";

export type Preset =
  | "best"
  | "4k"
  | "1440p"
  | "1080p"
  | "720p"
  | "480p"
  | "360p"
  | "audio_mp3"
  | "audio_flac";

export type SponsorBlockMode = "mark" | "remove";

export type DownloadMode = "auto" | "audio" | "mute";

export type VideoCodec = "auto" | "h264" | "av1";

export type VideoContainer = "auto" | "mp4" | "mkv" | "webm";

export type TemplateStyle = "custom" | "classic" | "clean" | "creator" | "dated";

export type DownloadStatus =
  | "queued"
  | "expanding"
  | "downloading"
  | "paused"
  | "completed"
  | "error"
  | "canceled";

export type ArchiveFormat = "zip" | "sevenz" | "targz";

export type ArchiveMode = "batch" | "link";

export type ArchiveLevel = "store" | "fast" | "normal" | "maximum";

export type ArchiveState =
  | ""
  | "queued"
  | "running"
  | "verifying"
  | "done"
  | "failed"
  | "canceled";

export interface ArchiveOptions {
  enabled: boolean;
  format: ArchiveFormat;
  mode: ArchiveMode;
  level: ArchiveLevel;
  deleteOriginals: boolean;
  nameTemplate: string;
  password: string;
  splitSize: string;
  verify: boolean;
}

export interface ArchiveJob {
  id: number;
  batchId: string;
  groupId: string;
  name: string;
  format: ArchiveFormat;
  state: string;
  progress: number;
  totalBytes: number;
  doneBytes: number;
  entryCount: number;
  path: string;
  error: string;
  failures: string[];
  createdAt: number;
  updatedAt: number;
}

export interface ArchiveProgress {
  jobId: number;
  percent: number;
  doneBytes: number;
  totalBytes: number;
  state: ArchiveState;
  entries: number;
  failures: string[];
}

export interface SiteProfile {
  id: string;
  host: string;
  preset: Preset;
  engine: Engine;
  connections: number;
  downloadDir: string;
  compress: boolean;
  format: ArchiveFormat;
  level: ArchiveLevel;
  deleteOriginals: boolean;
}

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
  theme: Theme;
  accent: Accent;
  density: Density;
  maxConcurrentDownloads: number;
  idmConnections: number;
  smartCategories: boolean;
  turtleMode: boolean;
  turtleRateLimit: string;
  minimizeToTray: boolean;
  runInBackground: boolean;
  notifyOnComplete: boolean;
  autoCheckAppUpdates: boolean;
  autoInstallTools: boolean;
  autoUpdateTools: boolean;
  archiveDefaultFormat: ArchiveFormat;
  archiveDefaultMode: ArchiveMode;
  archiveDefaultLevel: ArchiveLevel;
  archiveDeleteOriginals: boolean;
  archiveNameTemplate: string;
  archiveSplitSize: string;
  archiveVerify: boolean;
  siteProfiles: string;
  videoCodec: VideoCodec;
  videoContainer: VideoContainer;
  templateStyle: TemplateStyle;
  embedMetadata: boolean;
  embedThumbnail: boolean;
  pasteStartsDownload: boolean;
  clipboardWatch: boolean;
  memorySavingMode: boolean;
  cookiesFromBrowser: string;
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
  engine: Engine;
  allowPlaylist: boolean;
  downloadSubtitles: boolean;
  subtitleLangs: string;
  connections: number;
  videoFormatId: string;
  audioFormatId: string;
  archive: ArchiveOptions;
  scheduledAt: number;
  downloadMode: DownloadMode;
  videoCodec: VideoCodec;
  videoContainer: VideoContainer;
  templateStyle: TemplateStyle;
  embedMetadata: boolean;
  embedThumbnail: boolean;
  expectedChecksum: string;
  checksumAlgorithm: ChecksumAlgorithm;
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
  engine: string;
  thumbnailUrl: string;
  totalBytes: number;
  downloadedBytes: number;
  connections: number;
  speedBps: number;
  category: string;
  allowPlaylist: boolean;
  downloadSubtitles: boolean;
  subtitleLangs: string;
  videoFormatId: string;
  audioFormatId: string;
  batchId: string;
  groupId: string;
  playlistTitle: string;
  archiveState: ArchiveState;
  archivePath: string;
  notBefore: number;
  scheduled: boolean;
  errorCode: string;
  mirrors: string[];
  verifiedChecksum?: string;
}

export interface AddResult {
  url: string;
  status: "added" | "duplicate" | "invalid";
  message: string;
  id: number | null;
  code: string;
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
  /**
   * Local thumbnail file path, legacy data URL, or a remote metadata URL
   * awaiting conversion. Remote URLs are never loaded directly by the UI;
   * only local files and in-app demo URLs are rendered.
   */
  thumbnailUrl: string;
}

/** Keyset cursor for history pagination: the last row of the previous page. */
export interface HistoryCursor {
  completedAt: number;
  id: number;
}

export interface HistoryPage {
  items: HistoryItem[];
  nextCursor: HistoryCursor | null;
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

export interface AppUpdateInfo {
  currentVersion: string;
  latestVersion: string;
  updateAvailable: boolean;
  releaseNotes: string;
  publishedAt: string;
  canAutoInstall: boolean;
  assetUrl: string;
  assetName: string;
  releaseUrl: string;
}

export interface AppUpdateInstallResult {
  installed: boolean;
  version: string;
  message: string;
}

export interface BrowserExtension {
  label: string;
  version: string;
  running: boolean;
}

export interface ExtensionStatus {
  connected: boolean;
  clients: number;
  installed: BrowserExtension[];
  /** Chromium browsers found on this computer, default choice first. */
  availableBrowsers?: string[];
  /** Browser an automatic install would pick. */
  defaultBrowser?: string | null;
  socket: string;
  appDataDir: string;
  extensionId: string;
  edgeExtensionId: string;
  geckoId: string;
  hostInstalled: boolean;
  hostSource: string | null;
  /** Version advertised by the published update manifest. */
  latestExtensionVersion?: string;
}

export interface InstallReport {
  sourcePath: string;
  installedPath: string;
  hostVersion: string;
  targets: string[];
  warnings: string[];
}

export type BrowserInstallState = "installed" | "pending" | "failed";

export interface BrowserInstall {
  label: string;
  policyPath: string;
  status: BrowserInstallState;
  detail: string;
  launcher: string | null;
  version: string | null;
}

export interface BrowserUpdate {
  label: string;
  removed: string[];
  to: string;
}

export interface PolicyReport {
  browsers: BrowserInstall[];
  elevated: boolean;
  launched: string | null;
  /** Stale extension copies deleted before the policy ran. */
  updated?: BrowserUpdate[];
  /** Browser whose extensions page was opened to finish the update. */
  pageOpened?: string | null;
  /**
   * Windows only: staged unpacked extension folder to load manually when the
   * browser ignored the policy (self-hosted force-install needs a managed PC).
   */
  unpackedPath?: string | null;
  warnings: string[];
}

export interface BrowserSetupReport {
  host: InstallReport | null;
  hostError: string | null;
  policy: PolicyReport;
}

export interface BrowserRemoveResult {
  label: string;
  policyPath: string;
  status: "removed" | "absent" | "failed" | string;
  detail: string;
}

export interface RemovePolicyReport {
  removed: boolean;
  browsers: BrowserRemoveResult[];
  elevated: boolean;
  warnings: string[];
  detail: string;
}

export interface RuntimeInfo {
  appDataDir: string;
  managedYtDlpPath: string;
  defaultDownloadDir: string;
  version: string;
}

export interface DiskUsage {
  totalBytes: number;
  availableBytes: number;
}

export interface MediaFormatOption {
  formatId: string;
  label: string;
  kind: "video" | "audio" | "combined";
  height: number | null;
  ext: string;
  vcodec: string;
  acodec: string;
  tbrKbps: number | null;
  filesizeBytes: number | null;
  language: string;
}

export interface UrlPreview {
  kind: "file" | "media";
  url: string;
  engine: string;
  title: string;
  extractor: string;
  thumbnailUrl: string;
  fileName: string;
  contentType: string;
  duration: string;
  sizeBytes: number;
  acceptsRanges: boolean;
  requiresHttps: boolean;
  formats: MediaFormatOption[];
}

export interface ToolInstallOutcome {
  name: string;
  status: string;
  version: string;
  path: string;
  message: string;
}

export interface ToolsBootstrapReport {
  results: ToolInstallOutcome[];
  anyUpdated: boolean;
}

export interface SubtitleTrack {
  label: string;
  language: string;
  vtt: string;
}

export interface MediaStreamInfo {
  url: string;
  mime: string;
  title: string;
  isAudio: boolean;
  transcoded: boolean;
  filePath: string;
  thumbnail: string;
  subtitles: SubtitleTrack[];
  backend: PlaybackBackend;
  source: MediaSourceRef | null;
}

export type PlaybackBackend = "mpv" | "html5";
export type MediaSourceKind = "queue" | "history";
export interface MediaSourceRef {
  kind: MediaSourceKind;
  id: number;
}

export interface PlayerPrefs {
  /** 0..1 */
  volume: number;
  muted: boolean;
  /** Picker value: "0.75" | "1" | "1.25" | "1.5" | "2" (or a custom numeric string) */
  speed: string;
  loop: boolean;
}

export interface MpvStartOptions {
  startSeconds: number;
  /** 0..100 */
  volume: number;
  muted: boolean;
  /** 1 = normal speed */
  speed: number;
  loop: boolean;
}

export interface MpvStartRequest {
  sessionId: string;
  source: MediaSourceRef;
  options: MpvStartOptions;
}

export type MpvSessionStatus = "starting" | "playing" | "paused" | "ended" | "error";

export interface MpvSessionState {
  sessionId: string;
  source: MediaSourceRef;
  isAudio: boolean;
  hasWindow: boolean;
  status: MpvSessionStatus;
  /** Seconds; 0 when unknown. */
  position: number;
  /** Seconds; 0 when unknown. */
  duration: number;
  /** 0..100 */
  volume: number;
  muted: boolean;
  speed: number;
  loop: boolean;
  fullscreen: boolean;
  buffering: boolean;
  /** "code: detail" only when status === "error". */
  error: string | null;
}

export type MpvExitReason = "stopped" | "quit" | "eof" | "error";

export interface MpvExitInfo {
  sessionId: string;
  reason: MpvExitReason;
  position: number;
  duration: number;
  error: string | null;
}

export interface MpvStatus {
  available: boolean;
  path: string | null;
  version: string | null;
  session: MpvSessionState | null;
}

export type MpvControlAction =
  | { type: "setPaused"; paused: boolean }
  | { type: "seek"; seconds: number }
  | { type: "setVolume"; volume: number }
  | { type: "setMuted"; muted: boolean }
  | { type: "setSpeed"; speed: number }
  | { type: "setLoop"; loop: boolean }
  | { type: "setFullscreen"; fullscreen: boolean }
  | { type: "replay" }
  | { type: "showWindow" };

export type MpvPhase =
  | "idle"
  | "starting"
  | "playing"
  | "paused"
  | "ended"
  | "error"
  | "closed";

export interface MpvUiState {
  phase: MpvPhase;
  sessionId: string | null;
  position: number;
  duration: number;
  buffering: boolean;
  /** 0..1 UI scale */
  volume: number;
  muted: boolean;
  /** Picker value */
  speed: string;
  loop: boolean;
  fullscreen: boolean;
  hasWindow: boolean;
  isAudio: boolean;
  restoredFrom: number;
  error: string | null;
  lastExit: MpvExitReason | null;
}

export interface PlayerRemuxProgress {
  kind: "queue" | "history";
  id: number;
  percent: number | null;
}

export interface SegmentRecord {
  index: number;
  start: number;
  end: number;
  downloaded: number;
}

export interface DownloadTelemetry {
  id: number;
  downloadedBytes: number;
  totalBytes: number;
  percent: number;
  speedBps: number;
  eta: string;
  connectionsActive: number;
  fragmentIndex: number | null;
  fragmentCount: number | null;
}

export interface TelemetryItem {
  id: number;
  speedBps: number;
  downloadedBytes: number;
  totalBytes: number;
  connections: number;
}

export interface Telemetry {
  totalSpeedBps: number;
  activeCount: number;
  downloadedBytes: number;
  totalBytes: number;
  items: TelemetryItem[];
}

export interface AppError {
  message: string;
}
