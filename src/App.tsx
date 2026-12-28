import {
  Suspense,
  lazy,
  useCallback,
  useEffect,
  useMemo,
  useRef,
  useState,
} from "react";
import {
  api,
  isTauri,
  closeWindow,
  listenProgressBatch,
  listenDownloadWarning,
  listenArchiveChanged,
  listenArchiveProgress,
  listenHistoryChanged,
  listenPlayerRemuxProgress,
  listenPlaylistDuplicates,
  listenQueueChanged,
  listenToolsUpdated,
  minimizeWindow,
  toggleMaximizeWindow,
  listenWindowResized,
  windowIsMaximized,
} from "./api";
import { BrandMark } from "./components/BrandMark";
import { Modal } from "./components/Dialog";
import { DownloadsView, type QueueFilter } from "./components/DownloadsView";
import { SpeedSparkline } from "./components/SpeedSparkline";
import { AppWaves, SidebarWaves } from "./components/Waves";
import { Toast, type ToastAction, type ToastState } from "./components/Toast";
import { UpdateModal } from "./components/UpdateModal";
import { errorFromParts, errorMessage } from "./errors";
import { bumpDevCounter, probeHiddenClass } from "./devProbe";
import {
  LANGUAGES,
  LANGUAGE_NATIVE,
  LANGUAGE_SHORT,
  dictionaries,
  directionFor,
  loadDictionary,
  makeT,
  parseLanguage,
  type TFunction,
} from "./i18n";
import { demoSnapshot } from "./demo";
import { defaultDownloadOptions } from "./downloadOptions";
import { formatSpeed } from "./format";
import {
  applyProgressBatch,
  applyTelemetry,
  retainActive,
  seedDemo,
  useTotals,
} from "./live";
import { readStoredTab, persistTab, type Tab } from "./tabs";
import { useClipboardWatch } from "./useClipboardWatch";
import type {
  Accent,
  ArchiveJob,
  AppUpdateInfo,
  Density,
  DownloadItem,
  HistoryCursor,
  HistoryItem,
  Language,
  MediaStreamInfo,
  Settings,
  Theme,
} from "./types";

const HistoryView = lazy(() =>
  import("./components/HistoryView").then((module) => ({
    default: module.HistoryView,
  })),
);
const SettingsView = lazy(() =>
  import("./components/SettingsView").then((module) => ({
    default: module.SettingsView,
  })),
);
const ExtensionView = lazy(() =>
  import("./components/ExtensionView").then((module) => ({
    default: module.ExtensionView,
  })),
);
const MediaPlayerModal = lazy(() =>
  import("./components/MediaPlayerModal").then((module) => ({
    default: module.MediaPlayerModal,
  })),
);

const DEFAULT_SETTINGS: Settings = {
  downloadDir: "",
  language: "en",
  preset: "best",
  template: "%(title)s [%(id)s].%(ext)s",
  concurrentFragments: 16,
  sponsorblockEnabled: false,
  sponsorblockMode: "mark",
  sponsorblockCategories: "sponsor,selfpromo,interaction",
  proxy: "",
  rateLimit: "",
  theme: "dark",
  accent: "coral",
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
  siteProfiles: "[]",
  videoCodec: "auto",
  videoContainer: "auto",
  templateStyle: "classic",
  embedMetadata: false,
  embedThumbnail: false,
  pasteStartsDownload: false,
  clipboardWatch: false,
  memorySavingMode: true,
  cookiesFromBrowser: "",
};

const storedLanguage: Language =
  typeof window !== "undefined"
    ? parseLanguage(window.localStorage.getItem("zylra-language"))
    : "en";

/** Only the coral palette ships; any stored, URL or legacy value maps to it. */
function normalizeAccent(_value?: string | null): Accent {
  return "coral";
}

const storedAccent = (): Accent =>
  normalizeAccent(window.localStorage.getItem("zylra-accent"));

const prefersDarkScheme = (): boolean =>
  typeof window.matchMedia === "function" &&
  window.matchMedia("(prefers-color-scheme: dark)").matches;

/** Resolves legacy "system" values to the concrete light or dark theme so
    the two-button theme control always has a visible selection. */
const normalizeTheme = (value: string | null | undefined): Theme => {
  if (value === "dark" || value === "light") return value;
  if (value === "system") return prefersDarkScheme() ? "dark" : "light";
  return "dark";
};

const storedTheme = (): Theme =>
  normalizeTheme(window.localStorage.getItem("zylra-theme"));

const storedDensity = (): Density => {
  const value = window.localStorage.getItem("zylra-density");
  return value === "compact" ? "compact" : "comfortable";
};

const storedTab = (): Tab =>
  typeof window === "undefined" ? "downloads" : readStoredTab(window.localStorage);

const SIDEBAR_STORAGE_KEY = "zylra-sidebar-collapsed";

const storedSidebarCollapsed = (): boolean =>
  typeof window !== "undefined" &&
  window.localStorage.getItem(SIDEBAR_STORAGE_KEY) === "1";

// Seed the sidebar sparkline with the combined throughput of every queue row,
// aligned to the most recent samples.
export function totalSeries(sparklines: Record<number, number[]>): number[] {
  const series = Object.values(sparklines).filter((entry) => entry.length > 0);
  if (!series.length) return [];
  const length = Math.min(
    48,
    Math.max(...series.map((entry) => entry.length)),
  );
  return Array.from({ length }, (_, index) =>
    series.reduce((sum, entry) => {
      const offset = length - entry.length;
      const value = index + offset >= 0 ? entry[index + offset] ?? 0 : 0;
      return sum + value;
    }, 0),
  );
}

export function sameItem(a: DownloadItem, b: DownloadItem): boolean {
  if (a === b) return true;
  const keys = Object.keys(b) as (keyof DownloadItem)[];
  if (Object.keys(a).length !== keys.length) return false;
  for (const key of keys) {
    if (a[key] !== b[key]) return false;
  }
  return true;
}

/** Keeps the previous item objects (and the previous array) when a queue
 * refresh returns identical fields, so memoised rows skip a render. */
export function mergeQueue(
  current: DownloadItem[],
  next: DownloadItem[],
): DownloadItem[] {
  if (current.length === next.length) {
    let identical = true;
    for (let index = 0; index < next.length; index += 1) {
      if (!sameItem(current[index], next[index])) {
        identical = false;
        break;
      }
    }
    if (identical) return current;
  }
  const byId = new Map(current.map((item) => [item.id, item]));
  return next.map((item) => {
    const old = byId.get(item.id);
    return old && sameItem(old, item) ? old : item;
  });
}

/** Subscribes to the live totals alone so progress batches never re-render
 * the whole App tree. */
function SidebarTelemetry({ t, seed }: { t: TFunction; seed: number[] | null }) {
  const totals = useTotals();
  return (
    <div className="sidebar-telemetry">
      <div className="spark-head">
        <span className="eyebrow">{t("totalSpeed")}</span>
        <span className="spark-value mono" dir="ltr">
          {formatSpeed(totals.totalSpeedBps)}
        </span>
      </div>
      <SpeedSparkline
        value={totals.totalSpeedBps}
        seed={seed}
        label={t("speedSparkLabel")}
      />
    </div>
  );
}

function Icon({ name, size = 18 }: { name: string; size?: number }) {
  const common = {
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.9,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    "aria-hidden": true,
  };
  switch (name) {
    case "download":
      return (
        <svg {...common}>
          <path d="M12 2.6v11" />
          <path d="m5.8 8.6 6.2 6.2 6.2-6.2" />
          <path d="M2.9 20.9h18.2" />
        </svg>
      );
    case "extension":
      return (
        <svg {...common}>
          <path d="M4 8a2 2 0 0 1 2-2h3.5V5a2.5 2.5 0 0 1 5 0v1H18a2 2 0 0 1 2 2v3.5h-1a2.5 2.5 0 0 0 0 5h1V20a2 2 0 0 1-2 2h-3.5v-1a2.5 2.5 0 0 0-5 0v1H6a2 2 0 0 1-2-2v-3.5h1a2.5 2.5 0 0 0 0-5H4V8Z" />
        </svg>
      );
    case "history":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="9.3" />
          <path d="M12 6.9V12l3.3 2" />
        </svg>
      );
    case "settings":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="3" />
          <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.9l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.9-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.9.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.9 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.9l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.9.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.9-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.9V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1Z" />
        </svg>
      );
    case "sun":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="4" />
          <path d="M12 2v2M12 20v2M4.9 4.9l1.4 1.4M17.7 17.7l1.4 1.4M2 12h2M20 12h2M4.9 19.1l1.4-1.4M17.7 6.3l1.4-1.4" />
        </svg>
      );
    case "moon":
      return (
        <svg {...common}>
          <path d="M21 12.8A9 9 0 1 1 11.2 3a7 7 0 0 0 9.8 9.8Z" />
        </svg>
      );
    case "link":
      return (
        <svg {...common}>
          <path d="M10 13a5 5 0 0 0 7 0l2-2a5 5 0 0 0-7-7l-1 1" />
          <path d="M14 11a5 5 0 0 0-7 0l-2 2a5 5 0 0 0 7 7l1-1" />
        </svg>
      );
    case "more":
      return (
        <svg {...common}>
          <circle cx="12" cy="3.2" r="2.5" fill="currentColor" stroke="none" />
          <circle cx="12" cy="12" r="2.5" fill="currentColor" stroke="none" />
          <circle cx="12" cy="20.8" r="2.5" fill="currentColor" stroke="none" />
        </svg>
      );
    case "search":
      return (
        <svg {...common} strokeWidth={2.1}>
          <circle cx="11" cy="11" r="7" />
          <path d="m20 20-3.6-3.6" />
        </svg>
      );
    case "eye":
      return (
        <svg {...common}>
          <path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12Z" />
          <circle cx="12" cy="12" r="3" />
        </svg>
      );
    case "gauge":
      return (
        <svg {...common}>
          <path d="M4.4 18.4a8.9 8.9 0 1 1 15.2 0" strokeWidth="2.6" />
          <path
            d="M11.6 15.6 16.8 8c.4-.6 1.4-.4 1.6.3.6 2.6-.5 5.3-2.9 6.6l-3.9.7Z"
            fill="currentColor"
            stroke="none"
          />
        </svg>
      );
    case "external":
      return (
        <svg {...common}>
          <path d="M18.5 13.5V18a2.5 2.5 0 0 1-2.5 2.5H6A2.5 2.5 0 0 1 3.5 18V8.5A2.5 2.5 0 0 1 6 6h4.5" />
          <path d="M14 4.5h5.5V10" />
          <path d="M10 14 19.5 4.5" />
        </svg>
      );
    case "sliders":
      return (
        <svg {...common}>
          <path d="M4 7h9" />
          <path d="M18 7h2" />
          <circle cx="15.5" cy="7" r="2.5" />
          <path d="M4 17h2" />
          <path d="M11 17h9" />
          <circle cx="8.5" cy="17" r="2.5" />
        </svg>
      );
    case "check":
      return (
        <svg {...common}>
          <path d="m5 13 4 4L19 7" />
        </svg>
      );
    case "x":
      return (
        <svg {...common}>
          <path d="M6 6l12 12M18 6 6 18" />
        </svg>
      );
    case "clipboard":
      return (
        <svg {...common}>
          <rect x="8" y="3" width="8" height="4" rx="1.4" />
          <path d="M16 5h2a2 2 0 0 1 2 2v12a2 2 0 0 1-2 2H6a2 2 0 0 1-2-2V7a2 2 0 0 1 2-2h2" />
          <path d="M8 12h5M8 16h8" />
        </svg>
      );
    case "upload":
      return (
        <svg {...common}>
          <path d="M12 16V4" />
          <path d="m7 9 5-5 5 5" />
          <path d="M5 15v3a2 2 0 0 0 2 2h10a2 2 0 0 0 2-2v-3" />
        </svg>
      );
    case "trash":
      return (
        <svg {...common}>
          <path d="M4 7h16" />
          <path d="M9 7V5a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v2" />
          <path d="M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12" />
          <path d="M10 11v6M14 11v6" />
        </svg>
      );
    case "keyboard":
      return (
        <svg {...common}>
          <rect x="2.5" y="6" width="19" height="12" rx="2.2" />
          <path d="M6 10h1M10 10h1M14 10h1M18 10h.5M6 14h1M18 14h.5M9 14h6" />
        </svg>
      );
    case "play":
      return (
        <svg {...common}>
          <path
            d="M6.4 4.6v14.8L20 12 6.4 4.6Z"
            fill="currentColor"
            stroke="currentColor"
            strokeWidth="1.4"
            strokeLinejoin="round"
          />
        </svg>
      );
    case "pause":
      return (
        <svg {...common}>
          <rect x="6.5" y="5" width="4" height="14" rx="1.6" fill="currentColor" stroke="none" />
          <rect x="13.5" y="5" width="4" height="14" rx="1.6" fill="currentColor" stroke="none" />
        </svg>
      );
    case "pauseBold":
      return (
        <svg {...common}>
          <rect x="4.1" y="4.1" width="6.5" height="15.8" rx="2.2" fill="currentColor" stroke="none" />
          <rect x="13.4" y="4.1" width="6.5" height="15.8" rx="2.2" fill="currentColor" stroke="none" />
        </svg>
      );
    case "info":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="9" />
          <path d="M12 11v5" />
          <circle cx="12" cy="7.6" r="1" fill="currentColor" stroke="none" />
        </svg>
      );
    case "globe":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="9" />
          <path d="M3 12h18" />
          <path d="M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.6-3.8-9S9.5 5.6 12 3Z" />
        </svg>
      );
    case "chevron":
      return (
        <svg {...common}>
          <path d="m6 9 6 6 6-6" />
        </svg>
      );
    default:
      return null;
  }
}

export { Icon };

/** Frameless window buttons drawn over the top-right corner (top-left in RTL). */
function WindowControls({ t, maximized }: { t: TFunction; maximized: boolean }) {
  return (
    <div className="window-controls">
      <button
        type="button"
        className="window-control"
        onClick={() => void minimizeWindow()}
        aria-label={t("windowMinimize")}
        title={t("windowMinimize")}
      >
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          <path d="M1.5 8h13" />
        </svg>
      </button>
      <button
        type="button"
        className="window-control"
        onClick={() => void toggleMaximizeWindow()}
        aria-label={t(maximized ? "windowRestore" : "windowMaximize")}
        title={t(maximized ? "windowRestore" : "windowMaximize")}
      >
        {maximized ? (
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <rect x="2" y="4.5" width="11" height="11" rx="0.8" />
            <path d="M5 4.5V2h9v9h-2.5" />
          </svg>
        ) : (
          <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
            <rect x="2" y="2" width="12" height="12" rx="0.8" />
          </svg>
        )}
      </button>
      <button
        type="button"
        className="window-control close"
        onClick={() => void closeWindow()}
        aria-label={t("close")}
        title={t("close")}
      >
        <svg viewBox="0 0 16 16" width="16" height="16" aria-hidden="true">
          <path d="m2 2 12 12M14 2 2 14" />
        </svg>
      </button>
    </div>
  );
}

export default function App() {
  const [tab, setTab] = useState<Tab>(storedTab);
  const [language, setLanguage] = useState<Language>(storedLanguage);
  const [localeTick, setLocaleTick] = useState(0);
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [queue, setQueue] = useState<DownloadItem[]>([]);
  const [history, setHistory] = useState<HistoryItem[]>([]);
  const [historyLoaded, setHistoryLoaded] = useState(false);
  const [historyQuery, setHistoryQuery] = useState("");
  const [historyHasMore, setHistoryHasMore] = useState(false);
  const [historyLoadingMore, setHistoryLoadingMore] = useState(false);
  const historyRequestRef = useRef(0);
  const historyCursorRef = useRef<HistoryCursor | null>(null);
  const historyQueryRef = useRef("");
  const historyLoadingMoreRef = useRef(false);
  const demoHistoryRef = useRef<HistoryItem[]>([]);
  historyQueryRef.current = historyQuery;
  const [archiveJobs, setArchiveJobs] = useState<ArchiveJob[]>([]);
  const [toast, setToast] = useState<ToastState | null>(null);
  const [pendingUpdate, setPendingUpdate] = useState<AppUpdateInfo | null>(null);
  const [playingMedia, setPlayingMedia] = useState<MediaStreamInfo | null>(null);
  const [preparingMedia, setPreparingMedia] = useState<{
    kind: "queue" | "history";
    id: number;
    percent: number | null;
  } | null>(null);
  const prepareRequestRef = useRef(0);
  const [ready, setReady] = useState(false);
  const [accent, setAccent] = useState<Accent>(storedAccent);
  const [theme, setTheme] = useState<Theme>(storedTheme);
  const [density, setDensity] = useState<Density>(storedDensity);
  const [navOpen, setNavOpen] = useState(false);
  const [sidebarCollapsed, setSidebarCollapsed] = useState(storedSidebarCollapsed);
  const [shortcutsOpen, setShortcutsOpen] = useState(false);
  const [langOpen, setLangOpen] = useState(false);
  const [queueFilter, setQueueFilter] = useState<QueueFilter>("all");
  const [queueQuery, setQueueQuery] = useState("");
  const [speedSeed, setSpeedSeed] = useState<number[] | null>(null);
  const [maximized, setMaximized] = useState(false);
  const showWindowChrome = useMemo(
    () =>
      isTauri ||
      (typeof window !== "undefined" &&
        new URLSearchParams(window.location.search).has("demo")),
    [],
  );

  const t = useMemo(() => makeT(language), [language, localeTick]);
  useEffect(() => {
    if (dictionaries[language]) return;
    let cancelled = false;
    void loadDictionary(language)
      .then(() => {
        if (!cancelled) setLocaleTick((tick) => tick + 1);
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
    };
  }, [language]);
  useEffect(() => {
    bumpDevCounter("renders.app");
  });
  const notify = useCallback(
    (kind: ToastState["kind"], text: string, action?: ToastAction) => {
      setToast({ id: Date.now(), kind, text, action });
    },
    [],
  );

  const refreshQueue = useCallback(async () => {
    if (!isTauri) return;
    try {
      const next = await api.listQueue();
      retainActive(
        new Set(
          next
            .filter((item) => item.status === "downloading")
            .map((item) => item.id),
        ),
      );
      setQueue((current) => mergeQueue(current, next));
    } catch (error) {
      console.error(error);
    }
  }, []);

  const filterDemoHistory = useCallback((query: string) => {
    const needle = query.trim().toLowerCase();
    if (!needle) return demoHistoryRef.current;
    return demoHistoryRef.current.filter((item) =>
      [item.title, item.url, item.extractor, item.videoId, item.filePath]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
  }, []);

  const loadHistoryFirstPage = useCallback(
    async (query: string) => {
      const request = ++historyRequestRef.current;
      historyLoadingMoreRef.current = false;
      setHistoryLoadingMore(false);
      historyCursorRef.current = null;
      if (!isTauri) {
        setHistory(filterDemoHistory(query));
        setHistoryHasMore(false);
        setHistoryLoaded(true);
        return;
      }
      try {
        const page = await api.listHistoryPage(query, null, 100);
        if (request !== historyRequestRef.current) return;
        setHistory(page.items);
        historyCursorRef.current = page.nextCursor;
        setHistoryHasMore(page.nextCursor !== null);
        setHistoryLoaded(true);
      } catch (error) {
        console.error(error);
        if (request === historyRequestRef.current) setHistoryLoaded(true);
      }
    },
    [filterDemoHistory],
  );

  const loadMoreHistory = useCallback(async () => {
    if (!isTauri) return;
    if (historyLoadingMoreRef.current) return;
    const cursor = historyCursorRef.current;
    if (!cursor) return;
    historyLoadingMoreRef.current = true;
    setHistoryLoadingMore(true);
    const request = historyRequestRef.current;
    try {
      const page = await api.listHistoryPage(
        historyQueryRef.current,
        cursor,
        100,
      );
      if (request !== historyRequestRef.current) return;
      setHistory((current) => {
        const seen = new Set(current.map((item) => item.id));
        return [
          ...current,
          ...page.items.filter((item) => !seen.has(item.id)),
        ];
      });
      historyCursorRef.current = page.nextCursor;
      setHistoryHasMore(page.nextCursor !== null);
    } catch (error) {
      console.error(error);
    } finally {
      if (request === historyRequestRef.current) {
        historyLoadingMoreRef.current = false;
        setHistoryLoadingMore(false);
      }
    }
  }, []);

  const refreshHistory = useCallback(async () => {
    await loadHistoryFirstPage(historyQueryRef.current);
  }, [loadHistoryFirstPage]);

  const refreshHistoryNow = useCallback(() => {
    void refreshHistory();
  }, [refreshHistory]);

  const refreshArchives = useCallback(async () => {
    if (!isTauri) return;
    try {
      setArchiveJobs(await api.listArchiveJobs());
    } catch (error) {
      console.error(error);
    }
  }, []);

  const refreshTelemetry = useCallback(async () => {
    if (!isTauri) return;
    try {
      applyTelemetry(await api.getTelemetry());
    } catch (error) {
      console.error(error);
    }
  }, []);

  const refreshAll = useCallback(async () => {
    await Promise.all([refreshQueue(), refreshTelemetry(), refreshArchives()]);
  }, [refreshQueue, refreshTelemetry, refreshArchives]);

  const refreshCurrent = useCallback(() => {
    void refreshAll();
    if (tab === "history") void refreshHistory();
  }, [refreshAll, refreshHistory, tab]);

  const addClipboardUrl = useCallback(
    async (url: string) => {
      if (!isTauri) return;
      try {
        const summary = await api.addDownloads(
          [url],
          defaultDownloadOptions(settings),
        );
        const firstInvalid = summary.results.find(
          (result) => result.status === "invalid" && (result.code || result.message),
        );
        const parts = [
          t("addSummaryAdded", { count: summary.added }),
          t("addSummaryDuplicates", { count: summary.duplicates }),
          t("addSummaryInvalid", { count: summary.invalid }),
        ];
        if (summary.invalid > 0 && firstInvalid) {
          parts.push(errorFromParts(t, firstInvalid.code, firstInvalid.message));
        }
        notify(summary.added > 0 ? "success" : "info", parts.join(" · "));
        void refreshAll();
      } catch (error) {
        notify("error", errorMessage(t, error));
      }
    },
    [notify, refreshAll, settings, t],
  );

  useClipboardWatch({
    enabled: isTauri && ready && settings.clipboardWatch,
    onCandidate: (candidate) => {
      notify("info", t("clipboardFoundToast"), {
        label: t("clipboardFoundAdd"),
        onClick: () => {
          void addClipboardUrl(candidate);
        },
      });
    },
    onUnavailable: () => notify("error", t("clipboardUnavailable")),
  });

  const tabRef = useRef(tab);
  useEffect(() => {
    tabRef.current = tab;
  }, [tab]);

  useEffect(() => {
    let cancelled = false;
    async function bootstrap() {
      if (!isTauri) {
        const params = new URLSearchParams(window.location.search);
        if (params.has("demo")) {
          const languageParam = parseLanguage(params.get("lang"));
          const themeParam = params.get("theme") === "light" ? "light" : "dark";
          const accentValue = normalizeAccent(params.get("accent"));
          const snapshot = demoSnapshot({
            language: languageParam,
            theme: themeParam,
            accent: accentValue,
          });
          if (cancelled) return;
          setSettings(snapshot.settings);
          setLanguage(snapshot.language);
          setTheme(snapshot.theme);
          setAccent(snapshot.accent);
          setDensity(snapshot.settings.density);
          setQueue(snapshot.queue);
          demoHistoryRef.current = snapshot.history;
          seedDemo(snapshot.progress, snapshot.sparklines, snapshot.telemetry);
          setSpeedSeed(totalSeries(snapshot.sparklines));
          setArchiveJobs(snapshot.archiveJobs);
          setReady(true);
          return;
        }
        notify("error", makeT("en")("backendUnavailable"));
        setReady(true);
        return;
      }
      try {
        const loaded = await api.getSettings();
        if (cancelled) return;
        const resolvedTheme = normalizeTheme(loaded.theme);
        const normalized = {
          ...loaded,
          theme: resolvedTheme,
          accent: normalizeAccent(loaded.accent),
        };
        setSettings(normalized);
        setLanguage(normalized.language);
        setAccent(normalized.accent);
        setTheme(resolvedTheme);
        setDensity(normalized.density);
        await refreshAll();
        if (loaded.autoCheckAppUpdates) {
          void api
            .checkAppUpdate()
            .then((info) => {
              if (!cancelled && info.updateAvailable) {
                setPendingUpdate(info);
              }
            })
            .catch(() => undefined);
        }
      } catch (error) {
        if (!cancelled) {
          notify("error", errorMessage(makeT("en"), error));
        }
      } finally {
        if (!cancelled) setReady(true);
      }
    }
    void bootstrap();
    return () => {
      cancelled = true;
    };
  }, [refreshAll, notify]);

  useEffect(() => {
    if (!isTauri) return;
    let unlistenQueue: (() => void) | undefined;
    let unlistenHistory: (() => void) | undefined;
    let unlistenProgress: (() => void) | undefined;
    let unlistenTools: (() => void) | undefined;
    let unlistenArchive: (() => void) | undefined;
    let unlistenArchiveProgress: (() => void) | undefined;
    let unlistenPlaylistDuplicates: (() => void) | undefined;
    let unlistenDownloadWarning: (() => void) | undefined;
    let unlistenRemuxProgress: (() => void) | undefined;
    let disposed = false;
    void listenQueueChanged(() => {
      // Queue mutations only affect the queue and totals; refetching the whole
      // history on every event made completed lists flicker.
      void refreshQueue();
      void refreshTelemetry();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenQueue = fn;
    });
    void listenHistoryChanged(() => {
      if (tabRef.current === "history") void refreshHistory();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenHistory = fn;
    });
    void listenProgressBatch((batch) => {
      // While hidden or minimised React stays quiet; Rust also suppresses the
      // timer and sends a full snapshot once the window is visible again.
      if (document.hidden) return;
      applyProgressBatch(batch);
    }).then((fn) => {
      if (disposed) fn();
      else unlistenProgress = fn;
    });
    void listenToolsUpdated((report) => {
      const updatedNames = report.results
        .filter((item) => item.status === "installed" || item.status === "updated")
        .map((item) => item.name);
      if (updatedNames.length > 0) {
        notify(
          "success",
          makeT(language)("toolsUpdatedToast", { tools: updatedNames.join(", ") }),
        );
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlistenTools = fn;
    });
    void listenArchiveChanged(() => {
      void refreshArchives();
      void refreshQueue();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenArchive = fn;
    });
    void listenArchiveProgress(() => {
      void refreshArchives();
    }).then((fn) => {
      if (disposed) fn();
      else unlistenArchiveProgress = fn;
    });
    void listenPlaylistDuplicates((payload) => {
      notify(
        "info",
        makeT(language)("playlistAllDuplicates", { count: payload.count }),
      );
    }).then((fn) => {
      if (disposed) fn();
      else unlistenPlaylistDuplicates = fn;
    });
    void listenDownloadWarning((payload) => {
      if (payload.code === "resume.unverified") {
        notify("info", makeT(language)("resumeUnverifiedNotice"));
      }
    }).then((fn) => {
      if (disposed) fn();
      else unlistenDownloadWarning = fn;
    });
    void listenPlayerRemuxProgress((payload) => {
      setPreparingMedia((current) =>
        current && current.kind === payload.kind && current.id === payload.id
          ? { ...current, percent: payload.percent }
          : current,
      );
    }).then((fn) => {
      if (disposed) fn();
      else unlistenRemuxProgress = fn;
    });
    return () => {
      disposed = true;
      unlistenQueue?.();
      unlistenHistory?.();
      unlistenProgress?.();
      unlistenTools?.();
      unlistenArchive?.();
      unlistenArchiveProgress?.();
      unlistenPlaylistDuplicates?.();
      unlistenDownloadWarning?.();
      unlistenRemuxProgress?.();
    };
  }, [refreshQueue, refreshHistory, refreshTelemetry, refreshArchives, language, notify]);

  // No periodic polling: progress arrives in batched events and the queue is
  // structural-only. Resync once when the window becomes visible or focused,
  // and tell Rust when the page is hidden so it stops sending progress events.
  useEffect(() => {
    const applyHiddenClass = () => {
      document.documentElement.classList.toggle("app-hidden", document.hidden);
      probeHiddenClass(document.hidden);
    };
    applyHiddenClass();
    if (!isTauri) {
      document.addEventListener("visibilitychange", applyHiddenClass);
      return () =>
        document.removeEventListener("visibilitychange", applyHiddenClass);
    }
    const syncHidden = () => {
      void api.setWindowHidden(document.hidden).catch(() => undefined);
    };
    const resync = () => {
      void refreshQueue();
      void refreshTelemetry();
      if (tabRef.current === "history") void refreshHistory();
    };
    const onVisibilityChange = () => {
      applyHiddenClass();
      syncHidden();
      if (!document.hidden) resync();
    };
    const onFocus = () => {
      if (!document.hidden) resync();
    };
    syncHidden();
    document.addEventListener("visibilitychange", onVisibilityChange);
    window.addEventListener("focus", onFocus);
    return () => {
      document.removeEventListener("visibilitychange", onVisibilityChange);
      window.removeEventListener("focus", onFocus);
    };
  }, [refreshQueue, refreshHistory, refreshTelemetry]);

  useEffect(() => {
    document.documentElement.lang = language;
    document.documentElement.dir = directionFor(language);
    window.localStorage.setItem("zylra-language", language);
  }, [language]);

  useEffect(() => {
    if (!isTauri) return;
    let cancelled = false;
    let unlisten: (() => void) | undefined;
    const sync = () => {
      void windowIsMaximized()
        .then((value) => {
          if (!cancelled) setMaximized(value);
        })
        .catch(() => undefined);
    };
    sync();
    window.addEventListener("resize", sync);
    void listenWindowResized(sync)
      .then((fn) => {
        if (cancelled) fn();
        else unlisten = fn;
      })
      .catch(() => undefined);
    return () => {
      cancelled = true;
      window.removeEventListener("resize", sync);
      unlisten?.();
    };
  }, []);

  useEffect(() => {
    document.documentElement.dataset.theme = theme;
    window.localStorage.setItem("zylra-theme", theme);
  }, [theme]);

  useEffect(() => {
    document.documentElement.dataset.accent = "coral";
    window.localStorage.setItem("zylra-accent", "coral");
  }, [accent]);

  useEffect(() => {
    document.documentElement.dataset.density = density;
    window.localStorage.setItem("zylra-density", density);
  }, [density]);

  useEffect(() => {
    persistTab(window.localStorage, tab);
  }, [tab]);

  // History is fetched only while its tab is open: entering the tab loads the
  // first page for the current search (debounced), typing refetches, and
  // leaving clears every page and the query.
  useEffect(() => {
    if (tab !== "history") {
      historyRequestRef.current += 1;
      historyCursorRef.current = null;
      historyLoadingMoreRef.current = false;
      setHistory([]);
      setHistoryLoaded(false);
      setHistoryHasMore(false);
      setHistoryLoadingMore(false);
      setHistoryQuery("");
      return;
    }
    setHistoryLoaded(false);
    const timer = window.setTimeout(() => {
      void loadHistoryFirstPage(historyQuery);
    }, 150);
    return () => window.clearTimeout(timer);
  }, [tab, historyQuery, loadHistoryFirstPage]);

  useEffect(() => {
    if (settings.language !== language) setLanguage(settings.language);
  }, [settings.language, language]);

  const saveSettings = useCallback(
    async (next: Settings) => {
      const previous = settings;
      setSettings(next);
      setLanguage(next.language);
      setAccent(next.accent);
      setTheme(next.theme);
      setDensity(next.density);
      if (!isTauri) return;
      try {
        const saved = await api.saveSettings(next);
        setSettings(saved);
        setLanguage(saved.language);
        setAccent(saved.accent);
        setTheme(saved.theme);
        setDensity(saved.density);
      } catch (error) {
        setSettings(previous);
        notify("error", errorMessage(makeT(next.language), error));
      }
    },
    [notify, settings],
  );

  const changeLanguage = useCallback(
    (next: Language) => {
      setLangOpen(false);
      void saveSettings({ ...settings, language: next });
    },
    [saveSettings, settings],
  );

  useEffect(() => {
    if (!langOpen) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") setLangOpen(false);
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [langOpen]);

  const toggleSidebarCollapsed = useCallback(() => {
    setSidebarCollapsed((current) => {
      const next = !current;
      window.localStorage.setItem(SIDEBAR_STORAGE_KEY, next ? "1" : "0");
      return next;
    });
  }, []);

  const toggleTurtle = useCallback(async () => {
    if (!isTauri) return;
    try {
      const on = await api.toggleTurtleMode();
      setSettings((current) => ({ ...current, turtleMode: on }));
      notify(
        "info",
        on ? makeT(language)("turtleOn") : makeT(language)("turtleOff"),
      );
    } catch (error) {
      notify("error", errorMessage(makeT(language), error));
    }
  }, [language, notify]);

  const openPlayer = useCallback(
    async (kind: "queue" | "history", id: number) => {
      if (!isTauri) return;
      const request = prepareRequestRef.current + 1;
      prepareRequestRef.current = request;
      setPreparingMedia({ kind, id, percent: null });
      try {
        const info = await api.prepareMediaPlayback(kind, id);
        if (prepareRequestRef.current !== request) return;
        setPreparingMedia(null);
        setPlayingMedia(info);
      } catch (error) {
        if (prepareRequestRef.current !== request) return;
        setPreparingMedia(null);
        const message = errorMessage(t, error);
        // If the in-app player can't handle this file, fall back to the OS
        // default player so the user can still open it.
        const raw = String(error ?? "");
        if (
          raw.includes("not playable as audio or video") ||
          raw.includes("downloaded file is missing on disk")
        ) {
          try {
            if (kind === "queue") await api.openDownloadedFile(id);
            else await api.openHistoryFile(id);
            return;
          } catch {
            // Fall through to the error toast below.
          }
        }
        notify("error", message);
      }
    },
    [notify, t],
  );

  const playQueue = useCallback(
    (id: number) => {
      void openPlayer("queue", id);
    },
    [openPlayer],
  );

  const playHistory = useCallback(
    (id: number) => {
      void openPlayer("history", id);
    },
    [openPlayer],
  );

  const cancelPreparingMedia = useCallback(() => {
    if (preparingMedia) {
      void api
        .cancelMediaPreparation(preparingMedia.kind, preparingMedia.id)
        .catch(() => undefined);
    }
    prepareRequestRef.current += 1;
    setPreparingMedia(null);
  }, [preparingMedia]);

  useEffect(() => {
    if (!preparingMedia) return;
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key === "Escape") {
        event.preventDefault();
        cancelPreparingMedia();
      }
    };
    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [preparingMedia, cancelPreparingMedia]);

  const activeCount =
    queue.filter((item) => item.status === "downloading").length;
  const queuedCount = queue.filter(
    (item) => item.status === "queued" || item.status === "expanding",
  ).length;
  const openDownloadsFolder = useCallback(() => {
    if (!isTauri) {
      notify("info", `${t("openDownloadsFolder")} · ${settings.downloadDir}`);
      return;
    }
    void api.revealPath(settings.downloadDir).catch((error) => {
      notify("error", errorMessage(t, error));
    });
  }, [notify, settings.downloadDir, t]);

  const navItems: { key: Tab; label: string; icon: string }[] = [
    { key: "downloads", label: t("navDownloads"), icon: "download" },
    { key: "history", label: t("navHistory"), icon: "history" },
    { key: "extension", label: t("navExtension"), icon: "extension" },
    { key: "settings", label: t("navSettings"), icon: "settings" },
  ];

  const tabMeta: Record<Tab, { title: string; subtitle: string }> = {
    downloads: {
      title: t("navDownloads"),
      subtitle: t("downloadsSubtitle"),
    },
    history: { title: t("navHistory"), subtitle: t("historySubtitle") },
    extension: { title: t("extensionTitle"), subtitle: t("extensionSubtitle") },
    settings: { title: t("navSettings"), subtitle: t("settingsSubtitle") },
  };

  // While the prepare or player overlay is open it owns the keyboard
  // (Escape, playback shortcuts); don't switch tabs or open dialogs behind it.
  const playerOverlayOpen = playingMedia !== null || preparingMedia !== null;

  // Global shortcuts. Typing in a field always wins, so the composer never
  // loses keystrokes to a hotkey.
  useEffect(() => {
    function isTyping(target: EventTarget | null): boolean {
      const element = target as HTMLElement | null;
      if (!element) return false;
      const tag = element.tagName;
      return (
        tag === "INPUT" ||
        tag === "TEXTAREA" ||
        tag === "SELECT" ||
        element.isContentEditable
      );
    }

    function onKeyDown(event: KeyboardEvent) {
      if (playerOverlayOpen) return;
      const mod = event.ctrlKey || event.metaKey;

      if (mod && !event.shiftKey) {
        if (isTyping(event.target)) return;
        if (["1", "2", "3", "4"].includes(event.key)) {
          event.preventDefault();
          setTab(
            event.key === "1"
              ? "downloads"
              : event.key === "2"
                ? "history"
                : event.key === "3"
                  ? "extension"
                  : "settings",
          );
          setNavOpen(false);
          return;
        }
        if (event.key === "n" || event.key === "k") {
          event.preventDefault();
          setTab("downloads");
          setNavOpen(false);
          requestAnimationFrame(() => {
            document.getElementById("composer-urls")?.focus();
          });
          return;
        }
        if (event.key === "r") {
          event.preventDefault();
          refreshCurrent();
          return;
        }
      }

      if (event.shiftKey && mod && event.key.toLowerCase() === "v" && !isTyping(event.target)) {
        event.preventDefault();
        setTab("downloads");
        setNavOpen(false);
        window.dispatchEvent(new CustomEvent("zylra:quick-paste"));
        requestAnimationFrame(() => {
          document.getElementById("composer-urls")?.focus();
        });
        return;
      }

      if (event.key === "?" && !isTyping(event.target)) {
        event.preventDefault();
        setShortcutsOpen((open) => !open);
        return;
      }
      if (event.key === "Escape") {
        setNavOpen(false);
        setShortcutsOpen(false);
      }
    }

    window.addEventListener("keydown", onKeyDown);
    return () => window.removeEventListener("keydown", onKeyDown);
  }, [refreshCurrent, playerOverlayOpen]);

  return (
    <div className={sidebarCollapsed ? "app-shell sidebar-collapsed" : "app-shell"}>
      {navOpen && (
        <button
          type="button"
          className="nav-scrim"
          aria-label={t("close")}
          onClick={() => setNavOpen(false)}
        />
      )}
      <aside
        className={`sidebar${navOpen ? " open" : ""}${sidebarCollapsed ? " collapsed" : ""}`}
      >
        <SidebarWaves />
        <div className="sidebar-head">
          <div className="brand" data-tauri-drag-region>
            <span className="brand-mark">
              <BrandMark size={80} />
            </span>
            <div className="brand-text">
              <strong>{t("appName")}</strong>
              <span>{t("tagline")}</span>
            </div>
          </div>
          <button
            type="button"
            className="sidebar-toggle"
            onClick={toggleSidebarCollapsed}
            aria-label={t(sidebarCollapsed ? "sidebarExpand" : "sidebarCollapse")}
            title={t(sidebarCollapsed ? "sidebarExpand" : "sidebarCollapse")}
            aria-expanded={!sidebarCollapsed}
            aria-controls="sidebar-nav"
          >
            <svg
              viewBox="0 0 24 24"
              width="16"
              height="16"
              fill="none"
              stroke="currentColor"
              strokeWidth="2"
              strokeLinecap="round"
              strokeLinejoin="round"
              aria-hidden="true"
            >
              <path d="m14 6-6 6 6 6" />
            </svg>
          </button>
        </div>

        <nav id="sidebar-nav" className="nav" aria-label={t("appName")}>
          {navItems.map((item) => (
            <button
              key={item.key}
              type="button"
              className={tab === item.key ? "nav-item active" : "nav-item"}
              title={sidebarCollapsed ? item.label : undefined}
              aria-label={sidebarCollapsed ? item.label : undefined}
              onClick={() => {
                setTab(item.key);
                setNavOpen(false);
              }}
            >
              <Icon name={item.icon} />
              <span>{item.label}</span>
              {item.key === "downloads" && activeCount + queuedCount > 0 && (
                <em className="nav-badge">{activeCount + queuedCount}</em>
              )}
            </button>
          ))}
        </nav>

        <div className="sidebar-spacer" />

        <div className="sidebar-panel">
          <SidebarTelemetry t={t} seed={speedSeed} />

          <button
            type="button"
            className={settings.turtleMode ? "limit-button on" : "limit-button"}
            onClick={() => void toggleTurtle()}
            title={t("turtleHint")}
            role="switch"
            aria-checked={settings.turtleMode}
          >
            <span>{t("turtleMode")}</span>
            <span className="limit-track" aria-hidden="true">
              <span />
            </span>
          </button>

          <div className="sidebar-controls">
            <button
              type="button"
              className="side-control"
              onClick={() =>
                void saveSettings({
                  ...settings,
                  theme: theme === "dark" ? "light" : "dark",
                })
              }
              aria-label={t(theme === "dark" ? "themeLight" : "themeDark")}
              title={t(theme === "dark" ? "themeLight" : "themeDark")}
            >
              <Icon name={theme === "dark" ? "sun" : "moon"} size={18} />
            </button>
            <button
              type="button"
              className="side-control"
              onClick={() => setLangOpen((open) => !open)}
              aria-haspopup="listbox"
              aria-expanded={langOpen}
              aria-label={`${t("languageLabel")}: ${LANGUAGE_NATIVE[language]}`}
              title={t("languageLabel")}
            >
              <Icon name="globe" size={18} />
            </button>
            <div className="lang-picker">
              <button
                type="button"
                className="lang-select"
                onClick={() => setLangOpen((open) => !open)}
                aria-haspopup="listbox"
                aria-expanded={langOpen}
                aria-label={`${t("languageLabel")}: ${LANGUAGE_NATIVE[language]}`}
                title={t("languageLabel")}
              >
                <span dir="ltr">{LANGUAGE_SHORT[language]}</span>
                <Icon name="chevron" size={14} />
              </button>
              {langOpen && (
                <>
                  <button
                    type="button"
                    className="lang-scrim"
                    aria-label={t("close")}
                    tabIndex={-1}
                    onClick={() => setLangOpen(false)}
                  />
                  <div
                    className="lang-menu"
                    role="listbox"
                    aria-label={t("languageLabel")}
                  >
                    {LANGUAGES.map((value) => (
                      <button
                        key={value}
                        type="button"
                        role="option"
                        aria-selected={language === value}
                        className={language === value ? "active" : ""}
                        onClick={() => changeLanguage(value)}
                      >
                        <span className="lang-option-name">
                          {LANGUAGE_NATIVE[value]}
                        </span>
                        <span className="lang-option-code" dir="ltr">
                          {LANGUAGE_SHORT[value]}
                        </span>
                        <span className="lang-option-check" aria-hidden="true">
                          {language === value ? <Icon name="check" size={12} /> : null}
                        </span>
                      </button>
                    ))}
                  </div>
                </>
              )}
            </div>
          </div>
        </div>
      </aside>

      <main className="app-main">
        <AppWaves />
        {showWindowChrome && <WindowControls t={t} maximized={maximized} />}
        <header className="topbar" data-tauri-drag-region>
          <button
            type="button"
            className="nav-toggle"
            aria-label={t("appName")}
            aria-expanded={navOpen}
            onClick={() => setNavOpen((open) => !open)}
          >
            <svg viewBox="0 0 24 24" width="18" height="18" fill="none" stroke="currentColor" strokeWidth="1.9" strokeLinecap="round">
              <path d="M4 7h16" />
              <path d="M4 12h16" />
              <path d="M4 17h16" />
            </svg>
          </button>
          <div className="topbar-title">
            <h1>
              <span className="title-pen" aria-hidden="true">
                <svg
                  viewBox="0 0 28 36"
                  width="18"
                  height="22"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="3"
                  strokeLinecap="round"
                >
                  <path d="M5 33 23 3" />
                </svg>
              </span>
              {tabMeta[tab].title}
            </h1>
          </div>
          <div className="topbar-actions">
            {tab === "downloads" && (
              <label className="search-box">
                <Icon name="search" size={18} />
                <input
                  type="search"
                  value={queueQuery}
                  onChange={(event) => setQueueQuery(event.target.value)}
                  placeholder={t("searchPlaceholder")}
                  aria-label={t("searchPlaceholder")}
                  spellCheck={false}
                  autoComplete="off"
                />
              </label>
            )}
            {tab === "downloads" ? (
              <button
                type="button"
                className="icon-button"
                onClick={openDownloadsFolder}
                title={t("openDownloadsFolder")}
                aria-label={t("openDownloadsFolder")}
              >
                <Icon name="external" size={18} />
              </button>
            ) : (
              <button
                type="button"
                className="icon-button"
                onClick={() => setShortcutsOpen(true)}
                title={t("shortcutsButton")}
                aria-label={t("shortcutsButton")}
              >
                <Icon name="keyboard" size={17} />
              </button>
            )}
            <button
              type="button"
              className="icon-button"
              onClick={() => refreshCurrent()}
              title={t("refresh")}
              aria-label={t("refresh")}
            >
              <svg viewBox="0 0 24 24" width="20" height="20" fill="none" stroke="currentColor" strokeWidth="2.1" strokeLinecap="round">
                <path d="M3 12a9 9 0 0 1 15.5-6.2L21 8" />
                <path d="M21 4v4h-4" />
                <path d="M21 12a9 9 0 0 1-15.5 6.2L3 16" />
                <path d="M3 20v-4h4" />
              </svg>
            </button>
          </div>
        </header>

        {!ready ? (
          <div className="loading">{t("loading")}</div>
        ) : (
          <Suspense fallback={<div className="loading">{t("loading")}</div>}>
            {tab === "downloads" ? (
              <DownloadsView
                t={t}
                settings={settings}
                items={queue}
                archiveJobs={archiveJobs}
                onChanged={refreshAll}
                onPlay={playQueue}
                queueFilter={queueFilter}
                onQueueFilterChange={setQueueFilter}
                query={queueQuery}
                notify={notify}
              />
            ) : tab === "history" ? (
              <HistoryView
                t={t}
                language={language}
                items={history}
                loaded={historyLoaded}
                query={historyQuery}
                onQueryChange={setHistoryQuery}
                hasMore={historyHasMore}
                loadingMore={historyLoadingMore}
                onLoadMore={loadMoreHistory}
                onChanged={refreshHistoryNow}
                onPlay={playHistory}
                notify={notify}
              />
            ) : tab === "extension" ? (
              <ExtensionView t={t} notify={notify} />
            ) : (
              <SettingsView
                t={t}
                settings={settings}
                onOpenExtension={() => setTab("extension")}
                onSaved={(next) => {
                  setSettings(next);
                  setLanguage(next.language);
                  setAccent(next.accent);
                  setTheme(next.theme);
                  setDensity(next.density);
                  void refreshAll();
                }}
                notify={notify}
              />
            )}
          </Suspense>
        )}
      </main>

      {shortcutsOpen && (
        <Modal
          title={t("shortcutsTitle")}
          onClose={() => setShortcutsOpen(false)}
          closeLabel={t("close")}
        >
          <p className="muted small">{t("shortcutsHint")}</p>
          <ul className="shortcut-list">
            {[
              { keys: ["Ctrl", "1 / 2 / 3 / 4"], label: t("shortcutNavigate") },
              { keys: ["Ctrl", "N"], label: t("shortcutFocus") },
              { keys: ["Ctrl", "R"], label: t("shortcutRefresh") },
              { keys: ["Ctrl", "Shift", "V"], label: t("shortcutPaste") },
              { keys: ["?"], label: t("shortcutHelp") },
              { keys: ["Esc"], label: t("shortcutClose") },
            ].map((entry) => (
              <li key={entry.label}>
                <span>{entry.label}</span>
                <span className="shortcut-keys">
                  {entry.keys.map((key) => (
                    <kbd key={key}>{key}</kbd>
                  ))}
                </span>
              </li>
            ))}
          </ul>
        </Modal>
      )}

      {pendingUpdate && (
        <UpdateModal
          t={t}
          info={pendingUpdate}
          onClose={() => setPendingUpdate(null)}
          notify={notify}
        />
      )}

      {preparingMedia && (
        <div
          className="modal-backdrop"
          role="dialog"
          aria-modal="true"
          aria-label={t("playerPreparing")}
        >
          <div className="modal player-prepare-modal">
            <div className="player-prepare-body">
              <span className="player-spinner" aria-hidden="true" />
              <strong>{t("playerPreparing")}</strong>
              <span className="muted small">
                {preparingMedia.percent === null
                  ? t("playerPreparingHint")
                  : `${preparingMedia.percent}%`}
              </span>
              <div className="player-prepare-bar" aria-hidden="true">
                <span style={{ width: `${preparingMedia.percent ?? 0}%` }} />
              </div>
              <button
                type="button"
                className="btn ghost small"
                onClick={cancelPreparingMedia}
              >
                {t("cancel")}
              </button>
            </div>
          </div>
        </div>
      )}

      {playingMedia && (
        <Suspense fallback={null}>
          <MediaPlayerModal
            key={playingMedia.url}
            t={t}
            media={playingMedia}
            onClose={() => setPlayingMedia(null)}
            notify={notify}
          />
        </Suspense>
      )}

      {toast && (
        <Toast
          toast={toast}
          onDone={() => setToast(null)}
          closeLabel={t("close")}
        />
      )}
    </div>
  );
}
