import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, isTauri } from "../api";
import { formatBytes, formatPercentOf, formatSpeed } from "../format";
import { Picker } from "./Picker";
import type { TFunction } from "../i18n";
import type {
  ArchiveFormat,
  ArchiveJob,
  ArchiveLevel,
  ArchiveMode,
  DownloadItem,
  DownloadOptions,
  DownloadTelemetry,
  Engine,
  Preset,
  Settings,
  SiteProfile,
  Telemetry,
  UrlPreview,
} from "../types";
import { ConfirmDialog } from "./Dialog";
import { Icon } from "../App";

type Filter = "all" | "active" | "done";

/** Sidebar status chips collapse back to "all" when pressed twice. */
export type QueueFilter = "all" | "queued" | "active" | "done";

type Notify = (kind: "info" | "error" | "success", text: string) => void;

const PRESETS: { value: Preset; key: string }[] = [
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

const PLAYABLE_RE = /\.(mp4|m4v|webm|mov|mkv|avi|flv|ts|mp3|m4a|aac|ogg|opus|flac|wav)$/i;

const ALREADY_COMPRESSED_RE =
  /\.(mp4|m4v|mkv|webm|mov|avi|flv|ts|mp3|m4a|aac|ogg|opus|flac|wav|zip|7z|rar|gz|xz|bz2|zst|jpe?g|png|gif|webp|avif)$/i;

const ARCHIVE_FORMATS: { value: ArchiveFormat; label: string }[] = [
  { value: "zip", label: "ZIP" },
  { value: "sevenz", label: "7z" },
  { value: "targz", label: "tar.gz" },
];

const ARCHIVE_LEVELS: { value: ArchiveLevel; key: string }[] = [
  { value: "store", key: "archiveLevelStore" },
  { value: "fast", key: "archiveLevelFast" },
  { value: "normal", key: "archiveLevelNormal" },
  { value: "maximum", key: "archiveLevelMaximum" },
];

const ARCHIVE_MODES: { value: ArchiveMode; key: string }[] = [
  { value: "batch", key: "archiveModeBatch" },
  { value: "link", key: "archiveModeLink" },
];

function parseProfiles(raw: string): SiteProfile[] {
  try {
    const parsed = JSON.parse(raw || "[]");
    return Array.isArray(parsed) ? (parsed as SiteProfile[]) : [];
  } catch {
    return [];
  }
}

function hostMatches(host: string, target: string): boolean {
  const clean = host.trim().toLowerCase().replace(/^www\./, "");
  const value = target.trim().toLowerCase().replace(/^www\./, "");
  if (!clean || !value) return false;
  return value === clean || value.endsWith(`.${clean}`);
}

function urlHost(value: string): string {
  try {
    return new URL(value).hostname.toLowerCase();
  } catch {
    return "";
  }
}

function archiveStateLabel(t: TFunction, state: string): string | null {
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

function jobForItem(item: DownloadItem, jobs: ArchiveJob[]): ArchiveJob | undefined {
  return jobs.find(
    (job) =>
      job.batchId === item.batchId &&
      (job.groupId === "" || job.groupId === item.groupId) &&
      job.state !== "canceled" &&
      job.state !== "failed",
  );
}

function categoryClass(category: string): string {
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

function categoryLabel(t: TFunction, category: string): string {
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

function thumbLabel(item: DownloadItem): string {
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

function Sparkline({ values }: { values: number[] }) {
  const points = useMemo(() => {
    const series = values.length ? values : [0];
    const max = Math.max(...series, 1);
    const width = 120;
    const height = 30;
    if (series.length === 1) {
      return `0,${height} ${width},${height}`;
    }
    return series
      .map((value, index) => {
        const x = (index / (series.length - 1)) * width;
        const y = height - (Math.max(0, value) / max) * (height - 4) - 2;
        return `${x.toFixed(1)},${y.toFixed(1)}`;
      })
      .join(" ");
  }, [values]);

  return (
    <svg className="sparkline" viewBox="0 0 120 30" preserveAspectRatio="none" aria-hidden="true">
      <polyline points={points} fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinejoin="round" strokeLinecap="round" />
    </svg>
  );
}

function StatusPill({ t, status }: { t: TFunction; status: DownloadItem["status"] }) {
  const labels: Record<DownloadItem["status"], string> = {
    queued: t("statusQueued"),
    expanding: t("statusExpanding"),
    downloading: t("statusDownloading"),
    paused: t("statusPaused"),
    completed: t("statusCompleted"),
    error: t("statusError"),
    canceled: t("statusCanceled"),
  };
  return <span className={`status-pill ${status}`}>{labels[status]}</span>;
}

export function DownloadsView({
  t,
  settings,
  items,
  telemetry,
  progress,
  sparklines,
  archiveJobs,
  onChanged,
  onPlay,
  notify,
}: {
  t: TFunction;
  settings: Settings;
  items: DownloadItem[];
  telemetry: Telemetry | null;
  progress: Record<number, DownloadTelemetry>;
  sparklines: Record<number, number[]>;
  archiveJobs: ArchiveJob[];
  onChanged: () => void;
  onPlay: (id: number) => void;
  notify: Notify;
}) {
  const [urls, setUrls] = useState("");
  const [engine, setEngine] = useState<Engine>("auto");
  const [preset, setPreset] = useState<Preset>(settings.preset);
  const [videoFormatId, setVideoFormatId] = useState("");
  const [audioFormatId, setAudioFormatId] = useState("");
  const [connections, setConnections] = useState(settings.idmConnections);
  const [allowPlaylist, setAllowPlaylist] = useState(false);
  const [downloadSubtitles, setDownloadSubtitles] = useState(false);
  const [subtitleLangs, setSubtitleLangs] = useState("en");
  const [advanced, setAdvanced] = useState(false);
  const [template, setTemplate] = useState(settings.template);
  const [proxy, setProxy] = useState(settings.proxy);
  const [rateLimit, setRateLimit] = useState(settings.rateLimit);
  const [trimStart, setTrimStart] = useState("");
  const [trimEnd, setTrimEnd] = useState("");
  const [busy, setBusy] = useState(false);
  const [preview, setPreview] = useState<UrlPreview | null>(null);
  const [previewing, setPreviewing] = useState(false);
  const [filter, setFilter] = useState<Filter>("all");
  const [pendingRemove, setPendingRemove] = useState<DownloadItem | null>(null);
  const [confirmClearFinished, setConfirmClearFinished] = useState(false);
  const [dragActive, setDragActive] = useState(false);
  const [archiveEnabled, setArchiveEnabled] = useState(false);
  const [archiveFormat, setArchiveFormat] = useState<ArchiveFormat>(
    settings.archiveDefaultFormat,
  );
  const [archiveMode, setArchiveMode] = useState<ArchiveMode>(
    settings.archiveDefaultMode,
  );
  const [archiveLevel, setArchiveLevel] = useState<ArchiveLevel>(
    settings.archiveDefaultLevel,
  );
  const [archiveLevelTouched, setArchiveLevelTouched] = useState(false);
  const [archiveDelete, setArchiveDelete] = useState(
    settings.archiveDeleteOriginals,
  );
  const [archiveName, setArchiveName] = useState(settings.archiveNameTemplate);
  const [archivePassword, setArchivePassword] = useState("");
  const [archiveSplit, setArchiveSplit] = useState(settings.archiveSplitSize);
  const [scheduleAt, setScheduleAt] = useState("");
  // Rows added optimistically: they appear the moment the backend accepts the
  // link, then hand over to the real item as soon as it reaches the queue.
  const [pending, setPending] = useState<{ id: number; url: string }[]>([]);
  const [menuFor, setMenuFor] = useState<number | null>(null);
  const [menuUp, setMenuUp] = useState(false);
  const pendingTimers = useRef<number[]>([]);
  const fileInput = useRef<HTMLInputElement | null>(null);

  useEffect(() => {
    // Never leave an encryption secret resident after submission or when the
    // archive setup is switched off.
    if (!archiveEnabled) setArchivePassword("");
  }, [archiveEnabled]);

  const profiles = useMemo(
    () => parseProfiles(settings.siteProfiles),
    [settings.siteProfiles],
  );

  const scheduleValue = useMemo(() => {
    if (!scheduleAt) return 0;
    const parsed = new Date(scheduleAt).getTime();
    if (!Number.isFinite(parsed)) return 0;
    return Math.floor(parsed / 1000);
  }, [scheduleAt]);

  const buildOptions = useCallback(
    (): DownloadOptions => ({
      downloadDir: settings.downloadDir,
      preset,
      template,
      concurrentFragments: settings.concurrentFragments,
      sponsorblockEnabled: settings.sponsorblockEnabled,
      sponsorblockMode: settings.sponsorblockMode,
      sponsorblockCategories: settings.sponsorblockCategories,
      trimStart,
      trimEnd,
      proxy,
      rateLimit,
      engine,
      allowPlaylist,
      downloadSubtitles,
      subtitleLangs,
      connections,
      videoFormatId,
      audioFormatId,
      archive: {
        enabled: archiveEnabled,
        format: archiveFormat,
        mode: archiveMode,
        level: archiveLevel,
        deleteOriginals: archiveDelete,
        nameTemplate: archiveName.trim() || "batch_%(date)s",
        password: archivePassword,
        splitSize: archiveSplit.trim(),
        verify: settings.archiveVerify,
      },
      scheduledAt: scheduleValue,
    }),
    [
      settings,
      preset,
      template,
      trimStart,
      trimEnd,
      proxy,
      rateLimit,
      engine,
      allowPlaylist,
      downloadSubtitles,
      subtitleLangs,
      connections,
      videoFormatId,
      audioFormatId,
      archiveEnabled,
      archiveFormat,
      archiveMode,
      archiveLevel,
      archiveDelete,
      archiveName,
      archivePassword,
      archiveSplit,
      scheduleValue,
    ],
  );

  const firstUrl = useMemo(
    () => urls.split(/\r?\n/).map((line) => line.trim()).find(Boolean) ?? "",
    [urls],
  );

  const linkCount = useMemo(
    () => urls.split(/\r?\n/).map((line) => line.trim()).filter(Boolean).length,
    [urls],
  );

  const pasteFromClipboard = useCallback(async () => {
    try {
      if (!navigator.clipboard?.readText) throw new Error("unavailable");
      const text = await navigator.clipboard.readText();
      const lines = text
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line && !line.startsWith("#"));
      if (!lines.length) {
        notify("info", t("clipboardEmpty"));
        return;
      }
      setUrls((current) => {
        const existing = current
          .split(/\r?\n/)
          .map((line) => line.trim())
          .filter(Boolean);
        const seen = new Set(existing);
        for (const line of lines) {
          if (!seen.has(line)) {
            seen.add(line);
            existing.push(line);
          }
        }
        return existing.join("\n");
      });
      notify("success", t("pasted"));
    } catch {
      notify("error", t("clipboardUnavailable"));
    }
  }, [notify, t]);

  const inspect = useCallback(async () => {
    if (!isTauri || !firstUrl) return;
    setPreviewing(true);
    setPreview(null);
    try {
      setPreview(await api.probeUrlPreview(firstUrl));
    } catch (error) {
      notify("error", String(error));
    } finally {
      setPreviewing(false);
    }
  }, [firstUrl, notify]);

  const add = useCallback(async () => {
    const list = urls
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    if (!list.length) {
      notify("error", t("noValidUrls"));
      return;
    }
    if (scheduleAt && scheduleValue * 1000 <= Date.now()) {
      notify("error", t("scheduleFutureError"));
      return;
    }
    if (!isTauri) {
      notify("error", t("backendUnavailable"));
      return;
    }
    setBusy(true);
    try {
      const summary = await api.addDownloads(list, buildOptions());
      const addedRows = summary.results
        .filter((result) => result.status === "added" && result.id !== null)
        .map((result) => ({ id: result.id as number, url: result.url }));
      if (addedRows.length) {
        setPending((current) => {
          const fresh = new Set(addedRows.map((row) => row.id));
          return [...current.filter((row) => !fresh.has(row.id)), ...addedRows];
        });
        const ids = addedRows.map((row) => row.id);
        const timer = window.setTimeout(() => {
          pendingTimers.current = pendingTimers.current.filter(
            (entry) => entry !== timer,
          );
          setPending((current) => current.filter((row) => !ids.includes(row.id)));
        }, 20000);
        pendingTimers.current.push(timer);
      }
      const parts = [
        t("addSummaryAdded", { count: summary.added }),
        t("addSummaryDuplicates", { count: summary.duplicates }),
        t("addSummaryInvalid", { count: summary.invalid }),
      ];
      notify(summary.added > 0 ? "success" : "info", parts.join(" · "));
      setUrls("");
      setPreview(null);
      setScheduleAt("");
      setArchivePassword("");
      onChanged();
    } catch (error) {
      notify("error", `${t("actionFailed")}: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  }, [urls, buildOptions, notify, t, onChanged, scheduleAt, scheduleValue]);

  const importFile = useCallback(
    async (file: File | undefined) => {
      if (!file) return;
      try {
        const text = await file.text();
        const lines = text
          .split(/\r?\n/)
          .map((line) => line.trim())
          .filter((line) => line && !line.startsWith("#"));
        setUrls((current) => [current, ...lines].filter(Boolean).join("\n"));
        notify("info", t("fileImported", { count: lines.length }));
      } catch (error) {
        notify("error", String(error));
      }
    },
    [notify, t],
  );

  useEffect(() => {
    setPreset(settings.preset);
    setConnections(settings.idmConnections);
    setTemplate(settings.template);
    setProxy(settings.proxy);
    setRateLimit(settings.rateLimit);
    setArchiveFormat(settings.archiveDefaultFormat);
    setArchiveMode(settings.archiveDefaultMode);
    setArchiveLevel(settings.archiveDefaultLevel);
    setArchiveLevelTouched(false);
    setArchiveDelete(settings.archiveDeleteOriginals);
    setArchiveName(settings.archiveNameTemplate);
    setArchiveSplit(settings.archiveSplitSize);
  }, [
    settings.preset,
    settings.idmConnections,
    settings.template,
    settings.proxy,
    settings.rateLimit,
    settings.archiveDefaultFormat,
    settings.archiveDefaultMode,
    settings.archiveDefaultLevel,
    settings.archiveDeleteOriginals,
    settings.archiveNameTemplate,
    settings.archiveSplitSize,
  ]);

  // A matching site profile seeds the composer as soon as its host appears.
  useEffect(() => {
    if (!profiles.length || !firstUrl) return;
    const host = urlHost(firstUrl);
    if (!host) return;
    const profile = profiles.find((entry) => hostMatches(entry.host, host));
    if (!profile) return;
    if (profile.preset) setPreset(profile.preset);
    if (profile.engine) setEngine(profile.engine);
    if (profile.connections) setConnections(profile.connections);
    setArchiveEnabled(profile.compress);
    if (profile.format) setArchiveFormat(profile.format);
    if (profile.level) setArchiveLevel(profile.level);
    setArchiveDelete(Boolean(profile.deleteOriginals));
  }, [firstUrl, profiles]);

  // Avoid spending CPU recompressing media, archives, and images that are
  // already compressed. Respect an explicit level choice by the user.
  const smartStore = useMemo(() => {
    const sources = urls
      .split(/\r?\n/)
      .map((line) => line.trim())
      .filter(Boolean);
    if (!sources.length) return false;
    return sources.every((source) => {
      const candidate = source === firstUrl
        ? preview?.fileName || preview?.title || source
        : source;
      return ALREADY_COMPRESSED_RE.test(candidate);
    });
  }, [firstUrl, preview?.fileName, preview?.title, urls]);

  useEffect(() => {
    if (!smartStore || archiveLevelTouched) return;
    setArchiveLevel("store");
  }, [smartStore, archiveLevelTouched]);

  // Optimistic rows hand over to their real queue item as soon as it lands.
  useEffect(() => {
    if (!pending.length) return;
    const known = new Set(items.map((item) => item.id));
    const remaining = pending.filter((row) => !known.has(row.id));
    if (remaining.length !== pending.length) setPending(remaining);
  }, [items, pending]);

  useEffect(
    () => () => {
      pendingTimers.current.forEach((timer) => window.clearTimeout(timer));
      pendingTimers.current = [];
    },
    [],
  );

  useEffect(() => {
    if (menuFor === null) return;
    const onKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") setMenuFor(null);
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [menuFor]);



  useEffect(() => {
    const onDragOver = (event: DragEvent) => {
      if (event.dataTransfer?.types.includes("Files") || event.dataTransfer?.types.includes("text/uri-list") || event.dataTransfer?.types.includes("text/plain")) {
        event.preventDefault();
        setDragActive(true);
      }
    };
    const onDragLeave = (event: DragEvent) => {
      if (!event.relatedTarget) setDragActive(false);
    };
    const onDrop = (event: DragEvent) => {
      event.preventDefault();
      setDragActive(false);
      const text = event.dataTransfer?.getData("text/plain") ?? "";
      const uriList = event.dataTransfer?.getData("text/uri-list") ?? "";
      const dropped = (text || uriList)
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter((line) => line && !line.startsWith("#"));
      if (dropped.length) {
        setUrls((current) => [current, ...dropped].filter(Boolean).join("\n"));
        return;
      }
      const file = event.dataTransfer?.files?.[0];
      if (file) void importFile(file);
    };
    window.addEventListener("dragover", onDragOver);
    window.addEventListener("dragleave", onDragLeave);
    window.addEventListener("drop", onDrop);
    return () => {
      window.removeEventListener("dragover", onDragOver);
      window.removeEventListener("dragleave", onDragLeave);
      window.removeEventListener("drop", onDrop);
    };
  }, [importFile]);

  const act = useCallback(
    async (action: () => Promise<unknown>) => {
      try {
        await action();
        onChanged();
      } catch (error) {
        notify("error", String(error));
      }
    },
    [notify, onChanged],
  );

  const filtered = items.filter((item) => {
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

  // Pending rows never belong to the "done" tab, and they vanish the instant
  // the real item shows up.
  const pendingRows =
    filter === "done"
      ? []
      : pending.filter((row) => !items.some((item) => item.id === row.id));

  const copy = useCallback(
    async (value: string) => {
      try {
        await navigator.clipboard.writeText(value);
        notify("info", t("copied"));
      } catch {
        notify("error", t("actionFailed"));
      }
    },
    [notify, t],
  );

  const queueTotals = telemetry ?? {
    totalSpeedBps: 0,
    activeCount: 0,
    downloadedBytes: 0,
    totalBytes: 0,
    items: [],
  };

  return (
    <div className="view downloads-view">
      <section className="composer card">
        <div className="composer-head">
          <div className="composer-heading">
            <div className="composer-title">
              <h2>{t("sectionAdd")}</h2>
              <span className={linkCount ? "link-count ready" : "link-count"}>
                {linkCount ? t("linksReady", { count: linkCount }) : t("linksEmpty")}
              </span>
            </div>
            <p className="composer-hint">{t("composerLead")}</p>
          </div>
          <div className="composer-tools">
            <button
              type="button"
              className="btn ghost small"
              onClick={() => void pasteFromClipboard()}
              title={`${t("paste")} · Ctrl+V`}
            >
              <Icon name="clipboard" size={15} />
              <span>{t("paste")}</span>
            </button>
            {linkCount > 0 && (
              <button
                type="button"
                className="btn subtle small icon"
                onClick={() => {
                  setUrls("");
                  setPreview(null);
                }}
                title={t("clearLinks")}
                aria-label={t("clearLinks")}
              >
                <Icon name="trash" size={15} />
              </button>
            )}
            <button
              type="button"
              className="btn ghost small"
              onClick={() => fileInput.current?.click()}
            >
              <Icon name="upload" size={15} />
              <span>{t("importTxt")}</span>
            </button>
            <input
              ref={fileInput}
              type="file"
              accept=".txt,text/plain"
              hidden
              onChange={(event) => {
                void importFile(event.target.files?.[0]);
                event.target.value = "";
              }}
            />
          </div>
        </div>

        <div className="composer-main">
          <div className="link-bench">
            <textarea
              id="composer-urls"
              className="url-input"
              dir="ltr"
              rows={5}
              spellCheck={false}
              value={urls}
              placeholder={t("urlsPlaceholder2")}
              onChange={(event) => {
                setUrls(event.target.value);
                if (videoFormatId || audioFormatId) {
                  setVideoFormatId("");
                  setAudioFormatId("");
                }
              }}
            />
            <div className="link-bench-foot">
              <span className="field-hint">{t("addHint")}</span>
              <kbd className="kbd">Ctrl V</kbd>
            </div>
          </div>

          <div className="composer-side">
            <div className="hero-actions">
              <button
                type="button"
                className="btn primary hero-download"
                onClick={() => void add()}
                disabled={busy || !urls.trim()}
              >
                <Icon name="plus" size={17} />
                {busy ? t("adding") : t("addButton")}
              </button>
              <button
                type="button"
                className="btn subtle small"
                onClick={() => void inspect()}
                disabled={!firstUrl || previewing}
                title={t("inspectHint")}
              >
                <Icon name="link" size={14} />
                {previewing ? t("probing") : t("probeButton")}
              </button>
            </div>

            <div className="preview">
              {preview ? (
                <>
                  <div className="preview-head">
                    <span
                      className="preview-file"
                      title={preview.fileName || preview.url}
                    >
                      {preview.fileName || hostOf(preview.url)}
                    </span>
                  </div>
                  <strong className="preview-title">
                    {preview.title || preview.fileName || firstUrl}
                  </strong>
                  <dl className="preview-grid">
                    <div>
                      <dt>{t("previewSize")}</dt>
                      <dd dir="ltr">
                        {preview.sizeBytes ? formatBytes(preview.sizeBytes) : "—"}
                      </dd>
                    </div>
                    <div>
                      <dt>{t("previewDuration")}</dt>
                      <dd dir="ltr">{preview.duration || "—"}</dd>
                    </div>
                  </dl>
                </>
              ) : (
                <div className="preview-empty">
                  <span className="preview-icon">
                    <Icon name="link" size={18} />
                  </span>
                  <span>{previewing ? t("probing") : t("previewTitle")}</span>
                </div>
              )}
            </div>
          </div>
        </div>

        <div className="options-row">
          <Picker
            value={preset}
            options={PRESETS.map((item) => ({
              value: item.value,
              label: t(item.key as Parameters<TFunction>[0]),
            }))}
              onChange={(value) => {
              setPreset(value as Preset);
              setVideoFormatId("");
            }}
            ariaLabel={t("presetLabel")}
          />

          {engine !== "idm" && (
            <>
              {preview && preview.formats.some((fmt) => fmt.kind !== "audio") && (
                <Picker
                  value={videoFormatId}
                  options={[
                    { value: "", label: t("videoPresetOption") },
                    { value: "audio_only", label: t("audioOnlyOption") },
                    ...preview.formats
                      .filter((fmt) => fmt.kind !== "audio")
                      .map((fmt) => ({
                        value: fmt.formatId,
                        label: fmt.filesizeBytes
                          ? `${fmt.label} · ${formatBytes(fmt.filesizeBytes)}`
                          : fmt.label,
                      })),
                  ]}
                  onChange={setVideoFormatId}
                  ariaLabel={t("videoFormatLabel")}
                />
              )}

              <Picker
                value={audioFormatId}
                options={[
                  { value: "", label: t("audioAuto") },
                  { value: "mp3", label: t("audioMp3") },
                  { value: "m4a", label: t("audioM4a") },
                  { value: "opus", label: t("audioOpus") },
                  { value: "flac", label: t("audioFlac") },
                  { value: "wav", label: t("audioWav") },
                  ...(preview?.formats
                    .filter((fmt) => fmt.kind === "audio")
                    .map((fmt) => ({
                      value: fmt.formatId,
                      label: fmt.filesizeBytes
                        ? `${fmt.label} · ${formatBytes(fmt.filesizeBytes)}`
                        : fmt.label,
                    })) ?? []),
                ]}
                onChange={setAudioFormatId}
                ariaLabel={t("audioFormatLabel")}
              />
            </>
          )}

          <button
            type="button"
            className="advanced-toggle"
            onClick={() => setAdvanced((value) => !value)}
            aria-expanded={advanced}
            aria-controls="composer-advanced"
          >
            <span>{t("advancedOptions")}</span>
            <small>{t("advancedSummaryHint")}</small>
          </button>
        </div>

        {advanced && (
          <>
            <div className="advanced-controls" id="composer-advanced">
              <div className="advanced-field">
                <span className="field-label">{t("engineLabel")}</span>
                <div className="segmented" role="group" aria-label={t("engineLabel")}>
                  {(["auto", "idm", "ytdlp"] as Engine[]).map((value) => (
                    <button
                      key={value}
                      type="button"
                      className={engine === value ? "active" : ""}
                      onClick={() => setEngine(value)}
                    >
                      {value === "auto" ? t("engineAuto") : value === "idm" ? t("engineIdm") : t("engineYtdlp")}
                    </button>
                  ))}
                </div>
              </div>

              <label className="advanced-field">
                <span className="field-label">
                  {t("connectionsLabel")} <b className="range-value">{connections}</b>
                </span>
                <input
                  type="range"
                  min={1}
                  max={16}
                  value={connections}
                  onChange={(event) => setConnections(Number(event.target.value))}
                />
              </label>

              <label className="checkbox">
                <input type="checkbox" checked={allowPlaylist} onChange={(event) => setAllowPlaylist(event.target.checked)} />
                <span>{t("playlistLabel")}</span>
              </label>

              <label className="checkbox">
                <input
                  type="checkbox"
                  checked={downloadSubtitles}
                  onChange={(event) => setDownloadSubtitles(event.target.checked)}
                />
                <span>{t("subtitlesLabel")}</span>
              </label>

              {downloadSubtitles && (
                <label className="advanced-field">
                  <span className="field-label">{t("subtitleLangsLabel")}</span>
                  <input
                    className="text-input small-input"
                    value={subtitleLangs}
                    onChange={(event) => setSubtitleLangs(event.target.value)}
                    placeholder="en,ar"
                    title={t("subtitleLangsHint")}
                  />
                </label>
              )}

              <label className="checkbox">
                <input
                  type="checkbox"
                  checked={archiveEnabled}
                  onChange={(event) => setArchiveEnabled(event.target.checked)}
                />
                <span>{t("archiveLabel")}</span>
              </label>

              {archiveEnabled && (
                <label className="advanced-field schedule-field">
                  <span className="field-label">{t("scheduleLabel")}</span>
                  <input
                    type="datetime-local"
                    className="text-input small-input"
                    value={scheduleAt}
                    onChange={(event) => setScheduleAt(event.target.value)}
                    title={t("scheduleHint")}
                  />
                  {scheduleAt && (
                    <button
                      type="button"
                      className="link-button"
                      onClick={() => setScheduleAt("")}
                    >
                      {t("scheduleClear")}
                    </button>
                  )}
                </label>
              )}
            </div>

        {archiveEnabled && (
          <div className="archive-panel">
            <div className="archive-panel-head">
              <strong>{t("archivePanelTitle")}</strong>
              <span className="field-hint">{t("archivePanelHint")}</span>
            </div>
            <div className="archive-grid">
              <label className="field">
                <span className="field-label">{t("archiveFormatLabel")}</span>
                <Picker
                  value={archiveFormat}
                  options={ARCHIVE_FORMATS}
                  onChange={(value) => setArchiveFormat(value as ArchiveFormat)}
                  ariaLabel={t("archiveFormatLabel")}
                />
              </label>

              <label className="field">
                <span className="field-label">{t("archiveModeLabel")}</span>
                <Picker
                  value={archiveMode}
                  options={ARCHIVE_MODES.map((entry) => ({
                    value: entry.value,
                    label: t(entry.key as Parameters<TFunction>[0]),
                  }))}
                  onChange={(value) => setArchiveMode(value as ArchiveMode)}
                  ariaLabel={t("archiveModeLabel")}
                />
              </label>

              <label className="field">
                <span className="field-label">{t("archiveLevelLabel")}</span>
                <Picker
                  value={archiveLevel}
                  options={ARCHIVE_LEVELS.map((entry) => ({
                    value: entry.value,
                    label: t(entry.key as Parameters<TFunction>[0]),
                  }))}
                  onChange={(value) => {
                    setArchiveLevelTouched(true);
                    setArchiveLevel(value as ArchiveLevel);
                  }}
                  ariaLabel={t("archiveLevelLabel")}
                />
              </label>

              <label className="field">
                <span className="field-label">{t("archiveNameLabel")}</span>
                <input
                  className="text-input"
                  value={archiveName}
                  onChange={(event) => setArchiveName(event.target.value)}
                  placeholder="batch_%(date)s"
                />
                <span className="field-hint">{t("archiveNameHint")}</span>
              </label>

              <label className="field">
                <span className="field-label">{t("archiveSplitLabel")}</span>
                <input
                  className="text-input"
                  value={archiveSplit}
                  onChange={(event) => setArchiveSplit(event.target.value)}
                  placeholder="2GB"
                />
                <span className="field-hint">{t("archiveSplitHint")}</span>
              </label>

              <label className="field">
                <span className="field-label">{t("archivePasswordLabel")}</span>
                <input
                  className="text-input"
                  type="password"
                  autoComplete="new-password"
                  value={archivePassword}
                  onChange={(event) => setArchivePassword(event.target.value)}
                  disabled={archiveFormat === "targz"}
                />
                <span className="field-hint">
                  {archiveFormat === "targz"
                    ? t("archivePasswordUnsupported")
                    : t("archivePasswordHint")}
                </span>
              </label>
            </div>

            <div className="archive-flags">
              <label className="checkbox">
                <input
                  type="checkbox"
                  checked={archiveDelete}
                  onChange={(event) => setArchiveDelete(event.target.checked)}
                />
                <span>{t("archiveDeleteLabel")}</span>
              </label>
              <span className="field-hint">{t("archiveDeleteHint")}</span>
            </div>

            <div className="archive-tips">
              {smartStore && (
                <p className="archive-tip">
                  {t("archiveSmartStore")}{" "}
                  {archiveLevel !== "store" && (
                    <button
                      type="button"
                      className="archive-tip-action"
                      onClick={() => {
                        setArchiveLevelTouched(false);
                        setArchiveLevel("store");
                      }}
                    >
                      {t("archiveAlreadyCompressed")}
                    </button>
                  )}
                </p>
              )}
              <span className="field-hint">{t("scheduleHint")}</span>
            </div>
          </div>
        )}

            <div className="advanced-grid">
              <label className="field">
                <span className="field-label">{t("templateLabel")}</span>
                <input
                  className="text-input"
                  dir="ltr"
                  value={template}
                  onChange={(event) => setTemplate(event.target.value)}
                />
                <span className="field-hint">{t("templateHint")}</span>
              </label>
              <label className="field">
                <span className="field-label">{t("proxyLabel")}</span>
                <input
                  className="text-input"
                  dir="ltr"
                  value={proxy}
                  onChange={(event) => setProxy(event.target.value)}
                  placeholder="socks5://127.0.0.1:1080"
                />
              </label>
              <label className="field">
                <span className="field-label">{t("rateLimitLabel")}</span>
                <input className="text-input" value={rateLimit} onChange={(event) => setRateLimit(event.target.value)} placeholder="2M" />
              </label>
              <div className="field">
                <span className="field-label">{t("trimLabel")}</span>
                <div className="trim-row">
                  <input className="text-input" value={trimStart} onChange={(event) => setTrimStart(event.target.value)} placeholder="00:00:10" aria-label={t("trimStartLabel")} />
                  <input className="text-input" value={trimEnd} onChange={(event) => setTrimEnd(event.target.value)} placeholder="00:01:00" aria-label={t("trimEndLabel")} />
                </div>
                <span className="field-hint">{t("trimHint")}</span>
              </div>
            </div>
          </>
        )}
      </section>

      <section className="queue">
        <header className="queue-head">
          <div className="filter-tabs" role="group" aria-label={t("sectionQueue")}>
            {(["all", "active", "done"] as Filter[]).map((value) => (
              <button key={value} type="button" className={filter === value ? "active" : ""} onClick={() => setFilter(value)}>
                {value === "all" ? t("filterAll") : value === "active" ? t("filterActive") : t("filterDone")}
              </button>
            ))}
          </div>
          <div className="queue-summary">
            <span dir="ltr">{formatSpeed(queueTotals.totalSpeedBps)}</span>
            <button type="button" className="btn subtle small" onClick={() => void act(api.pauseAll)}>
              {t("pauseAll")}
            </button>
            <button type="button" className="btn subtle small" onClick={() => void act(api.resumeAll)}>
              {t("resumeAll")}
            </button>
            <button type="button" className="btn subtle small" onClick={() => setConfirmClearFinished(true)}>
              {t("clearFinished")}
            </button>
          </div>
        </header>

        {filtered.length === 0 && pendingRows.length === 0 ? (
          <div className="empty card">
            <Icon name="download" size={26} />
            <p>{filter === "done" ? t("queueDoneEmpty") : filter === "active" ? t("queueActiveEmpty") : t("queueEmpty")}</p>
          </div>
        ) : (
          <ul className="queue-list">
            {pendingRows.map((row) => (
              <li key={`pending-${row.id}`} className="download-card card queued preparing">
                <div className="download-thumb">
                  <span className="thumb-fallback cat-other">
                    <Icon name="link" size={20} />
                  </span>
                </div>
                <div className="download-body">
                  <div className="download-top">
                    <div className="download-titles">
                      <strong className="mono" dir="ltr" title={row.url}>
                        {row.url}
                      </strong>
                      <span className="muted small">{hostOf(row.url)}</span>
                    </div>
                    <div className="download-meta">
                      <span className="row-category">{t("categoryFile")}</span>
                      <StatusPill t={t} status="queued" />
                    </div>
                  </div>
                  <div className="progress-row">
                    <div className="preparing-bar" aria-hidden="true" />
                    <span className="progress-value" aria-hidden="true" />
                  </div>
                  <div className="download-stats">
                    <span>{t("statusPreparingLink")}</span>
                  </div>
                </div>
              </li>
            ))}
            {filtered.map((item) => {
              const live = progress[item.id];
              const downloaded = live?.downloadedBytes ?? item.downloadedBytes;
              const total = live?.totalBytes || item.totalBytes;
              const percent = total ? formatPercentOf(downloaded, total) : item.progress;
              const speed = live?.speedBps ?? item.speedBps;
              const isActive = item.status === "downloading";
              const canPause =
                item.status === "downloading" ||
                item.status === "queued" ||
                item.status === "expanding";
              const job = jobForItem(item, archiveJobs);
              const archiveLabel = archiveStateLabel(t, item.archiveState);
              const archiveRunning =
                item.archiveState === "queued" ||
                item.archiveState === "running" ||
                item.archiveState === "verifying";
              const archivePercent = job
                ? Math.max(0, Math.min(100, job.progress))
                : 0;
              // No bytes yet: the link is still being resolved. Show a quiet
              // shimmer instead of a 0% bar, on the exact same track height.
              const preparing =
                item.status === "downloading" && (total ?? 0) === 0 && downloaded === 0;
              return (
                <li
                  key={item.id}
                  className={`download-card card ${item.status}${preparing ? " preparing" : ""}`}
                >
                  <div className="download-thumb">
                    {item.thumbnailUrl ? (
                      <img src={item.thumbnailUrl} alt="" loading="lazy" />
                    ) : (
                      <span className={`thumb-fallback ${categoryClass(item.category)}`}>
                        {thumbLabel(item)}
                      </span>
                    )}
                  </div>

                  <div className="download-body">
                    <div className="download-top">
                      <div className="download-titles">
                        <strong title={item.title || item.url}>
                          {item.title || item.url}
                        </strong>
                        <span className="muted small" title={item.url}>
                          {hostOf(item.url)}
                        </span>
                      </div>
                      <div className="download-meta">
                        <span className="row-category">
                          {categoryLabel(t, item.category)}
                        </span>
                        <StatusPill t={t} status={item.status} />
                        {archiveLabel && (
                          <span className={`archive-chip ${item.archiveState}`}>
                            {archiveLabel}
                            {archiveRunning && job
                              ? ` · ${archivePercent.toFixed(0)}%`
                              : ""}
                          </span>
                        )}
                      </div>
                    </div>

                    {archiveRunning && job && (
                      <div className="archive-track" aria-hidden="true">
                        <span style={{ width: `${archivePercent}%` }} />
                      </div>
                    )}

                    <div className="progress-row">
                      {preparing ? (
                        <>
                          <div className="preparing-bar" aria-hidden="true" />
                          <span className="progress-value" aria-hidden="true" />
                        </>
                      ) : (
                        <>
                          <div className="progress-track">
                            <span style={{ width: `${Math.max(0, Math.min(100, percent))}%` }} />
                          </div>
                          <span className="progress-value">{percent.toFixed(0)}%</span>
                        </>
                      )}
                    </div>

                    <div className="download-stats">
                      {preparing ? (
                        <span>{t("statusPreparingLink")}</span>
                      ) : (
                        <>
                          <span dir="ltr">
                            {formatBytes(downloaded)} /{" "}
                            {total ? formatBytes(total) : t("unknown")}
                          </span>
                          {isActive && (
                            <span className="speed" dir="ltr">
                              {formatSpeed(speed)}
                            </span>
                          )}
                          {isActive && item.eta && (
                            <span>{t("etaLabel")} {item.eta}</span>
                          )}
                        </>
                      )}
                      {item.status === "error" && (
                        <span className="error-text" dir="ltr" title={item.error}>
                          {item.error}
                        </span>
                      )}
                      {item.status === "completed" &&
                        job &&
                        job.state === "done" &&
                        job.failures.length > 0 && (
                          <span
                            className="error-text"
                            title={job.failures.join("\n")}
                          >
                            {t("archiveFailures", { count: job.failures.length })}
                          </span>
                        )}
                      {item.scheduled && item.status === "queued" && (
                        <span>
                          {t("schedulePending", {
                            time: new Date(item.notBefore * 1000).toLocaleString(),
                          })}
                        </span>
                      )}
                      <span className="spacer" />
                      {!preparing && <Sparkline values={sparklines[item.id] ?? []} />}
                    </div>

                    <div className="download-actions">
                      {item.status === "paused" ? (
                        <button type="button" className="btn ghost small" onClick={() => void act(() => api.resumeDownload(item.id))}>
                          {t("resume")}
                        </button>
                      ) : (
                        canPause && (
                          <button type="button" className="btn ghost small" onClick={() => void act(() => api.pauseDownload(item.id))}>
                            <Icon name="pause" size={13} />
                            {t("pause")}
                          </button>
                        )
                      )}
                      {item.status === "completed" &&
                        item.filePath &&
                        PLAYABLE_RE.test(item.filePath) && (
                          <button type="button" className="btn primary small" onClick={() => onPlay(item.id)}>
                            <Icon name="play" size={13} />
                            {t("playInApp")}
                          </button>
                        )}

                      <div className="more-menu">
                        <button
                          type="button"
                          className="btn subtle small icon more-menu-trigger"
                          aria-label={t("moreActions")}
                          aria-haspopup="menu"
                          aria-expanded={menuFor === item.id}
                          title={t("moreActions")}
                          onClick={(event) => {
                            if (menuFor === item.id) {
                              setMenuFor(null);
                              return;
                            }
                            const rect = event.currentTarget.getBoundingClientRect();
                            setMenuUp(window.innerHeight - rect.bottom < 300);
                            setMenuFor(item.id);
                          }}
                        >
                          <Icon name="more" size={15} />
                        </button>
                        {menuFor === item.id && (
                          <>
                            <button
                              type="button"
                              className="more-menu-scrim"
                              tabIndex={-1}
                              aria-hidden="true"
                              onClick={() => setMenuFor(null)}
                            />
                            <div
                              className={menuUp ? "more-menu-panel up" : "more-menu-panel"}
                              role="menu"
                              aria-label={t("moreActions")}
                            >
                              {(item.status === "error" || item.status === "canceled") && (
                                <button
                                  type="button"
                                  role="menuitem"
                                  className="more-menu-item"
                                  onClick={() => {
                                    setMenuFor(null);
                                    void act(() => api.retryDownload(item.id));
                                  }}
                                >
                                  {t("retry")}
                                </button>
                              )}
                              {item.status === "completed" && item.filePath && (
                                <>
                                  <button
                                    type="button"
                                    role="menuitem"
                                    className="more-menu-item"
                                    onClick={() => {
                                      setMenuFor(null);
                                      void act(() => api.openDownloadedFile(item.id));
                                    }}
                                  >
                                    {t("openFile")}
                                  </button>
                                  <button
                                    type="button"
                                    role="menuitem"
                                    className="more-menu-item"
                                    onClick={() => {
                                      setMenuFor(null);
                                      void act(() => api.revealInFolder(item.id));
                                    }}
                                  >
                                    {t("revealFolder")}
                                  </button>
                                </>
                              )}
                              {item.archiveState === "done" && item.archivePath && (
                                <>
                                  <button
                                    type="button"
                                    role="menuitem"
                                    className="more-menu-item"
                                    onClick={() => {
                                      setMenuFor(null);
                                      void act(() => api.openPath(item.archivePath));
                                    }}
                                  >
                                    {t("archiveOpen")}
                                  </button>
                                  <button
                                    type="button"
                                    role="menuitem"
                                    className="more-menu-item"
                                    onClick={() => {
                                      setMenuFor(null);
                                      void act(() => api.revealPath(item.archivePath));
                                    }}
                                  >
                                    {t("archiveReveal")}
                                  </button>
                                </>
                              )}
                              {archiveRunning && job && (
                                <button
                                  type="button"
                                  role="menuitem"
                                  className="more-menu-item danger"
                                  onClick={() => {
                                    setMenuFor(null);
                                    void act(() => api.cancelArchiveJob(job.id));
                                  }}
                                >
                                  {t("archiveCancel")}
                                </button>
                              )}
                              {item.archiveState === "" &&
                                item.batchId !== "" &&
                                items.some(
                                  (entry) =>
                                    (item.groupId
                                      ? entry.groupId === item.groupId
                                      : entry.batchId === item.batchId) &&
                                    entry.status === "completed",
                                ) &&
                                job === undefined && (
                                  <button
                                    type="button"
                                    role="menuitem"
                                    className="more-menu-item"
                                    title={t("archivePackNowHint")}
                                    onClick={() => {
                                      setMenuFor(null);
                                      void act(async () => {
                                        await api.packNow(item.id);
                                        notify("info", t("archiveStateQueued"));
                                      });
                                    }}
                                  >
                                    {t("archivePackNow")}
                                  </button>
                                )}
                              <button
                                type="button"
                                role="menuitem"
                                className="more-menu-item"
                                onClick={() => {
                                  setMenuFor(null);
                                  void copy(item.url);
                                }}
                              >
                                {t("copyUrl")}
                              </button>
                              <button
                                type="button"
                                role="menuitem"
                                className="more-menu-item danger"
                                onClick={() => {
                                  setMenuFor(null);
                                  setPendingRemove(item);
                                }}
                              >
                                {t("remove")}
                              </button>
                            </div>
                          </>
                        )}
                      </div>
                    </div>
                  </div>
                </li>
              );
            })}
          </ul>
        )}
      </section>

      <p className="footnote">{t("dlpNote")}</p>

      {pendingRemove && (
        <ConfirmDialog
          title={t("confirmTitle")}
          body={t("confirmRemoveBody")}
          confirmLabel={t("confirmDelete")}
          cancelLabel={t("confirmKeep")}
          destructive
          onCancel={() => setPendingRemove(null)}
          onConfirm={() => {
            const id = pendingRemove.id;
            setPendingRemove(null);
            void act(() => api.removeDownload(id));
          }}
        />
      )}

      {dragActive && (
        <div className="drop-overlay">
          <div className="drop-card">
            <Icon name="download" size={28} />
            <strong>{t("dropHint")}</strong>
          </div>
        </div>
      )}

      {confirmClearFinished && (
        <ConfirmDialog
          title={t("confirmTitle")}
          body={t("confirmClearFinishedBody")}
          confirmLabel={t("confirmDelete")}
          cancelLabel={t("confirmKeep")}
          destructive
          onCancel={() => setConfirmClearFinished(false)}
          onConfirm={() => {
            setConfirmClearFinished(false);
            void act(api.clearFinished);
          }}
        />
      )}
    </div>
  );

  function hostOf(value: string): string {
    try {
      return new URL(value).hostname;
    } catch {
      return value;
    }
  }
}
