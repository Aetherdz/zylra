import { convertFileSrc, invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import { probeEnabled } from "./devProbe";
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
  HistoryCursor,
  HistoryPage,
  MediaSourceKind,
  MediaStreamInfo,
  MpvControlAction,
  MpvExitInfo,
  MpvSessionState,
  MpvStartRequest,
  MpvStatus,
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

const THUMBNAIL_URL_PREFIXES = ["data:", "blob:", "asset:"];

/**
 * Maps a stored thumbnail value to an image source the WebView can load.
 * Remote http(s) previews are never loaded directly: they resolve to an empty
 * source so the list shows its fallback label until Rust downloads and resizes
 * the image into a local file. Local thumbnail files are served through
 * Tauri's asset protocol in the desktop app; demo data/blob/asset URLs pass
 * through unchanged.
 */
export function thumbnailSource(value: string): string {
  const trimmed = value.trim();
  if (!trimmed) return "";
  // Only inspect the first bytes so legacy base64 values are not copied whole.
  const schemeHead = trimmed.slice(0, 8).toLowerCase();
  if (schemeHead.startsWith("http://") || schemeHead.startsWith("https://")) {
    return "";
  }
  if (THUMBNAIL_URL_PREFIXES.some((prefix) => schemeHead.startsWith(prefix))) {
    return trimmed;
  }
  return isTauri ? convertFileSrc(trimmed) : trimmed;
}

type DevProbeWindow = Window & {
  __zylraIpcCalls?: number;
  __zylraResetIpcCalls?: () => void;
  __zylraProgressBatches?: number;
  __zylraProgressItems?: number;
  __zylraProgressFirstAt?: number;
  __zylraProgressLastAt?: number;
  __zylraProgressMinGapMs?: number;
  __zylraProgressWindow?: number[];
  __zylraProgressMaxPerSecond?: number;
  __zylraProgressTimes?: number[];
};

/** Dev-only acceptance probe: mirrors counters to localStorage so an external
 * harness can read them from the WebView profile without touching the app. */
function persistDevProbe(name: string, value: string | number): void {
  try {
    window.localStorage.setItem(name, String(value));
  } catch {
    // Storage can be unavailable in private or restricted profiles.
  }
}

async function call<T>(
  command: string,
  args?: Record<string, unknown>,
): Promise<T> {
  if (!isTauri) {
    throw new Error("backend-unavailable");
  }
  if (probeEnabled) {
    const scope = window as DevProbeWindow;
    const calls = (scope.__zylraIpcCalls ?? 0) + 1;
    scope.__zylraIpcCalls = calls;
    persistDevProbe("zylra.dev.ipcCalls", calls);
    scope.__zylraResetIpcCalls = () => {
      scope.__zylraIpcCalls = 0;
      persistDevProbe("zylra.dev.ipcCalls", 0);
    };
  }
  return invoke<T>(command, args);
}

function recordProgressBatch(event: { payload: DownloadTelemetry[] }): void {
  if (!probeEnabled) return;
  const scope = window as DevProbeWindow;
  const now = Date.now();
  const batches = (scope.__zylraProgressBatches ?? 0) + 1;
  scope.__zylraProgressBatches = batches;
  scope.__zylraProgressItems =
    (scope.__zylraProgressItems ?? 0) + event.payload.length;
  if (scope.__zylraProgressLastAt !== undefined) {
    const gap = now - scope.__zylraProgressLastAt;
    if (scope.__zylraProgressMinGapMs === undefined || gap < scope.__zylraProgressMinGapMs) {
      scope.__zylraProgressMinGapMs = gap;
      persistDevProbe("zylra.dev.progressMinGapMs", gap);
    }
  } else {
    scope.__zylraProgressFirstAt = now;
    persistDevProbe("zylra.dev.progressFirstAt", now);
  }
  scope.__zylraProgressLastAt = now;
  const times = [...(scope.__zylraProgressTimes ?? []), now].slice(-300);
  scope.__zylraProgressTimes = times;
  persistDevProbe("zylra.dev.progressTimes", JSON.stringify(times));
  const recent = (scope.__zylraProgressWindow ?? []).filter((at) => now - at < 1000);
  recent.push(now);
  scope.__zylraProgressWindow = recent;
  if (recent.length > (scope.__zylraProgressMaxPerSecond ?? 0)) {
    scope.__zylraProgressMaxPerSecond = recent.length;
    persistDevProbe("zylra.dev.progressMaxPerSecond", recent.length);
  }
  persistDevProbe("zylra.dev.progressBatches", batches);
  persistDevProbe("zylra.dev.progressItems", scope.__zylraProgressItems);
  persistDevProbe("zylra.dev.progressLastAt", now);
}

export const api = {
  getSettings: () => call<Settings>("get_settings"),
  setWindowHidden: (hidden: boolean) =>
    call<void>("set_window_hidden", { hidden }),
  saveSettings: (settings: Settings) =>
    call<Settings>("save_settings", { settings }),
  runtimeInfo: () => call<RuntimeInfo>("runtime_info"),
  diskUsage: (path: string) => call<DiskUsage>("disk_usage", { path }),
  extensionStatus: (force = false) =>
    call<ExtensionStatus>("extension_status", { force }),
  installExtensionHost: (path?: string) =>
    call<InstallReport>("install_extension_host", { path: path ?? null }),
  installBrowserExtension: (browser?: string, forcePolicy = false) =>
    call<BrowserSetupReport>("install_browser_extension", {
      browser: browser ?? null,
      forcePolicy,
    }),
  uninstallBrowserExtension: () =>
    call<import("./types").RemovePolicyReport>("uninstall_browser_extension"),
  diagnosticsInfo: () => call<string>("diagnostics_info"),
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
  setDownloadMirrors: (id: number, mirrors: string[]) =>
    call<string[]>("set_download_mirrors", { id, mirrors }),
  replaceDownloadUrl: (id: number, url: string) =>
    call<void>("replace_download_url", { id, url }),
  removeDownload: (id: number) => call<void>("remove_download", { id }),
  pauseAll: () => call<number>("pause_all"),
  resumeAll: () => call<number>("resume_all"),
  clearFinished: () => call<number>("clear_finished"),
  listHistoryPage: (
    query: string,
    cursor: HistoryCursor | null,
    limit = 100,
  ) => call<HistoryPage>("list_history_page", { query, cursor, limit }),
  clearHistory: () => call<number>("clear_history"),
  detectBinaries: () => call<BinariesReport>("detect_binaries"),
  checkYtDlpUpdate: () => call<UpdateCheck>("check_ytdlp_update"),
  updateYtDlp: () => call<UpdateResult>("update_ytdlp"),
  ensureMissingTools: () => call<ToolsBootstrapReport>("ensure_missing_tools"),
  updateAllTools: () => call<ToolsBootstrapReport>("update_all_tools"),
  prepareMediaPlayback: (
    kind: MediaSourceKind,
    id: number,
    backend?: "auto" | "html5",
  ) =>
    call<MediaStreamInfo>(
      "prepare_media_playback",
      backend === "html5" ? { kind, id, backend } : { kind, id },
    ),
  cancelMediaPreparation: (kind: MediaSourceKind, id: number) =>
    call<void>("cancel_media_preparation", { kind, id }),
  startMpvPlayback: (request: MpvStartRequest) =>
    call<MpvSessionState>("start_mpv_playback", { ...request }),
  mpvControl: (sessionId: string, action: MpvControlAction) =>
    call<void>("mpv_control", { sessionId, action }),
  stopMpvPlayback: (sessionId: string) =>
    call<void>("stop_mpv_playback", { sessionId }),
  mpvStatus: () => call<MpvStatus>("mpv_status"),
  setPlayerFullscreen: (fullscreen: boolean) =>
    call<void>("set_player_fullscreen", { fullscreen }),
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

export async function listenProgressBatch(
  handler: (payload: DownloadTelemetry[]) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<DownloadTelemetry[]>("progress-batch", (event) => {
    recordProgressBatch(event);
    handler(event.payload);
  });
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

export async function listenMpvState(
  handler: (payload: MpvSessionState) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<MpvSessionState>("mpv-state", (event) =>
    handler(event.payload),
  );
}

async function mainWindow() {
  if (!isTauri) return null;
  const { getCurrentWindow } = await import("@tauri-apps/api/window");
  return getCurrentWindow();
}

/** Frameless title bar: the app draws its own window buttons. */
export async function minimizeWindow(): Promise<void> {
  const window = await mainWindow();
  if (window) await window.minimize();
}

export async function toggleMaximizeWindow(): Promise<void> {
  const window = await mainWindow();
  if (window) await window.toggleMaximize();
}

export async function closeWindow(): Promise<void> {
  const window = await mainWindow();
  if (window) await window.close();
}

export async function windowIsMaximized(): Promise<boolean> {
  const window = await mainWindow();
  return window ? window.isMaximized() : false;
}

export async function listenWindowResized(
  handler: () => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen("tauri://resize", () => handler());
}

export async function listenMpvExit(
  handler: (payload: MpvExitInfo) => void,
): Promise<UnlistenFn> {
  if (!isTauri) return () => undefined;
  return listen<MpvExitInfo>("mpv-exit", (event) => handler(event.payload));
}
