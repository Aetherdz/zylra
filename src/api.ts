import { invoke } from "@tauri-apps/api/core";
import { listen, type UnlistenFn } from "@tauri-apps/api/event";
import type {
  AddSummary,
  BinariesReport,
  DownloadItem,
  DownloadOptions,
  HistoryItem,
  RuntimeInfo,
  Settings,
  UpdateCheck,
  UpdateResult,
} from "./types";

export const isTauri =
  typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

async function call<T>(command: string, args?: Record<string, unknown>): Promise<T> {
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
  listQueue: () => call<DownloadItem[]>("list_queue"),
  addDownloads: (urls: string[], options: DownloadOptions) =>
    call<AddSummary>("add_downloads", { urls, options }),
  handleDeepLink: (link: string, options: DownloadOptions) =>
    call<AddSummary>("handle_deep_link", { link, options }),
  pauseDownload: (id: number) => call<void>("pause_download", { id }),
  resumeDownload: (id: number) => call<void>("resume_download", { id }),
  retryDownload: (id: number) => call<void>("retry_download", { id }),
  removeDownload: (id: number) => call<void>("remove_download", { id }),
  clearFinished: () => call<number>("clear_finished"),
  listHistory: () => call<HistoryItem[]>("list_history"),
  searchHistory: (query: string) =>
    call<HistoryItem[]>("search_history", { query }),
  clearHistory: () => call<number>("clear_history"),
  detectBinaries: () => call<BinariesReport>("detect_binaries"),
  checkYtDlpUpdate: () => call<UpdateCheck>("check_ytdlp_update"),
  updateYtDlp: () => call<UpdateResult>("update_ytdlp"),
};

export async function listenQueueChanged(
  handler: () => void,
): Promise<UnlistenFn> {
  if (!isTauri) {
    return () => undefined;
  }
  return listen("queue-changed", () => handler());
}
