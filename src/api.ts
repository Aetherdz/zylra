import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AddSummary,
  AppUpdateInfo,
  BrowserSetupReport,
  ArchiveJob,
  ArchiveProgress,
  AppUpdateInstallResult,
  BinariesReport,
  DownloadItem,
  DownloadOptions,
  DownloadTelemetry,
  DiskUsage,
  ExtensionStatus,
  InstallReport,
  HistoryItem,
  MediaStreamInfo,
  PlayerRemuxProgress,
  RuntimeInfo,
  SegmentRecord,
  Settings,
  Telemetry,
  ToolsBootstrapReport,
  UpdateCheck,
  UpdateResult,
  UrlPreview,
} from "./types";

export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

const THUMBNAIL_URL_PREFIXES = [
  "data:",
  "http://",
  "https://",
  "blob:",
  "asset:",
];

/**
 * Maps a stored thumbnail value to an image source the WebView can load.
 * Remote URLs and legacy data URLs pass through unchanged; local thumbnail
 * files are served through Tauri's asset protocol in the desktop app.
 */
export function thumbnailSource(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return "";
  // Only inspect the first bytes so legacy base64 values are not copied whole.
  const schemeHead = trimmed.slice(0, 8).toLowerCase();
  if (THUMBNAIL_URL_PREFIXES.some((prefix) => schemeHead.startsWith(prefix))) {
    return trimmed;
  }
  return isTauri ? convertFileSrc(trimmed) : trimmed;
}

async function call<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (!isTauri) {
    throw new Error("backend-unavailable");
  }
  return invoke<T>(command, args);
}

export const api = {
  getSettings: () => call<Settings>("get_settings"),
  saveSettings: (settings: Settings) =>
    call<Settings>("save_settings", { settings }),
  runtimeInfo: () => call<RuntimeInfo>("runtime_info"),
  diskUsage: (path: string) => call<DiskUsage>("disk_usage", { path }),
  extensionStatus: (force = false) =>
    call<ExtensionStatus>("extension_status", { force }),
  installExtensionHost: (path?: string) =>
    call<InstallReport>("install_extension_host", { path: path ?? null }),
  installBrowserExtension: (browser?: string) =>
    call<BrowserSetupReport>("install_browser_extension", {
      browser: browser ?? null,
    }),
  launchBrowser: (launcher: string) =>
    call<void>("launch_browser", { launcher }),
  openExtensionPage: (launcher: string) =>
    call<void>("open_extension_page", { launcher }),
  listQueue: () => call<DownloadItem[]>("list_queue"),
  getTelemetry: () => call<Telemetry>("get_telemetry"),
  getSegments: (id: number) => call<SegmentRecord[]>("get_segments", { id }),
  addDownloads: (urls: string[], options: DownloadOptions) =>
    call<AddSummary>("add_downloads", { urls, options }),
  handleDeepLink: (link: string, options: DownloadOptions) =>
    call<AddSummary>("handle_deep_link", { link, options }),
  pauseDownload: (id: number) => call<void>("pause_download", { id }),
  resumeDownload: (id: number) => call<void>("resume_download", { id }),
  retryDownload: (id: number) => call<void>("retry_download", { id }),
  restartDownload: (id: number) => call<void>("restart_download", { id }),
  removeDownload: (id: number) => call<void>("remove_download", { id }),
  pauseAll: () => call<number>("pause_all"),
  resumeAll: () => call<number>("resume_all"),
  clearFinished: () => call<number>("clear_finished"),
  listHistory: () => call<HistoryItem[]>("list_history"),
  searchHistory: (query: string) =>
    call<HistoryItem[]>("search_history", { query }),
  clearHistory: () => call<number>("clear_history"),
  detectBinaries: () => call<BinariesReport>("detect_binaries"),
  checkYtDlpUpdate: () => call<UpdateCheck>("check_ytdlp_update"),
  updateYtDlp: () => call<UpdateResult>("update_ytdlp"),
  ensureMissingTools: () => call<ToolsBootstrapReport>("ensure_missing_tools"),
  updateAllTools: () => call<ToolsBootstrapReport>("update_all_tools"),
  prepareMediaPlayback: (kind: "queue" | "history", id: number) =>
    call<MediaStreamInfo>("prepare_media_playback", { kind, id }),
  cancelMediaPreparation: (kind: "queue" | "history", id: number) =>
    call<void>("cancel_media_preparation", { kind, id }),
  clearPlaybackCache: () => call<number>("clear_playback_cache"),
  openExternalPath: (path: string) => call<void>("open_path", { path }),
  openExternalUrl: (url: string) =>
    isTauri
      ? invoke<void>("plugin:opener|open_url", { url })
      : Promise.resolve(void window.open(url, "_blank", "noopener,noreferrer")),
  toggleTurtleMode: () => call<boolean>("toggle_turtle_mode"),
  pickDownloadFolder: () => call<string | null>("pick_download_folder"),
  openDownloadedFile: (id: number) => call<void>("open_downloaded_file", { id }),
  revealInFolder: (id: number) => call<void>("reveal_in_folder", { id }),
  openHistoryFile: (id: number) => call<void>("open_history_file", { id }),
  revealHistoryItem: (id: number) => call<void>("reveal_history_item", { id }),
  deleteHistoryEntry: (id: number) => call<boolean>("delete_history_entry", { id }),
  probeUrlPreview: (url: string) => call<UrlPreview>("probe_url_preview", { url }),
  listArchiveJobs: () => call<ArchiveJob[]>("list_archive_jobs"),
  cancelArchiveJob: (id: number) => call<void>("cancel_archive_job", { id }),
  packNow: (id: number) => call<number>("pack_now", { id }),
  openPath: (path: string) => call<void>("open_path", { path }),
  revealPath: (path: string) => call<void>("reveal_path", { path }),
  checkAppUpdate: () => call<AppUpdateInfo>("check_app_update"),
  installAppUpdate: () => call<AppUpdateInstallResult>("install_app_update"),
};

export async function listenQueueChanged(
  handler: () => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen("queue-changed", () => handler());
}

export async function listenHistoryChanged(
  handler: () => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen("history-changed", () => handler());
}

export async function listenDownloadProgress(
  handler: (payload: DownloadTelemetry) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<DownloadTelemetry>("download-progress", (event) =>
    handler(event.payload),
  );
}

export async function listenArchiveProgress(
  handler: (payload: ArchiveProgress) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<ArchiveProgress>("archive-progress", (event) =>
    handler(event.payload),
  );
}

export async function listenArchiveChanged(
  handler: () => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen("archive-changed", () => handler());
}

export type AppUpdateStage = "authorizing" | "installing" | "restarting";

export async function listenAppUpdateProgress(
  handler: (payload: { downloaded: number; total: number }) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<{ downloaded: number; total: number }>(
    "app-update-progress",
    (event) => handler(event.payload),
  );
}

export async function listenAppUpdateStage(
  handler: (payload: { stage: AppUpdateStage }) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<{ stage: AppUpdateStage }>("app-update-stage", (event) =>
    handler(event.payload),
  );
}

export async function listenToolsUpdated(
  handler: (payload: ToolsBootstrapReport) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<ToolsBootstrapReport>("tools-updated", (event) =>
    handler(event.payload),
  );
}

export async function listenPlaylistDuplicates(
  handler: (payload: { count: number }) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<{ count: number }>("playlist-duplicates", (event) =>
    handler(event.payload),
  );
}

export async function listenDownloadWarning(
  handler: (payload: { id: number; code: string }) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<{ id: number; code: string }>("download-warning", (event) =>
    handler(event.payload),
  );
}

export async function listenPlayerRemuxProgress(
  handler: (payload: PlayerRemuxProgress) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<PlayerRemuxProgress>("player-remux-progress", (event) =>
    handler(event.payload),
  );
}
