import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, isTauri } from "../api";
import { formatBytes, formatPercentOf, formatSpeed } from "../format";
import { Picker } from "./Picker";
import type { TFunction } from "../i18n";
import type {
  DownloadItem,
  DownloadOptions,
  DownloadTelemetry,
  Engine,
  Preset,
  Settings,
  Telemetry,
  UrlPreview,
} from "../types";
import { ConfirmDialog } from "./Dialog";
import { Icon } from "../App";

type Filter = "all" | "active" | "done";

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

function thumbLabel(item: DownloadItem): string {
  if (item.engine === "idm") return (item.category || "FILE").slice(0, 4);
  return item.category === "Audio" ? "AUD" : "VID";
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

function SegmentBar({ progress }: { progress?: DownloadTelemetry }) {
  if (!progress || !progress.segments.length) {
    return <div className="segment-bar idle" />;
  }
  return (
    <div className="segment-bar" aria-hidden="true">
      {progress.segments.map((segment) => {
        const length = segment.end > segment.start ? segment.end - segment.start + 1 : 1;
        const ratio = Math.min(1, segment.downloaded / length);
        return (
          <span key={segment.index} className={segment.active ? "segment active" : "segment"}>
            <span style={{ width: `${ratio * 100}%` }} />
          </span>
        );
      })}
    </div>
  );
}

function StatusPill({ t, status }: { t: TFunction; status: DownloadItem["status"] }) {
  const labels: Record<DownloadItem["status"], string> = {
    queued: t("statusQueued"),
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
  const fileInput = useRef<HTMLInputElement | null>(null);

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
    if (!isTauri) {
      notify("error", t("backendUnavailable"));
      return;
    }
    setBusy(true);
    try {
      const summary = await api.addDownloads(list, buildOptions());
      const parts = [
        t("addSummaryAdded", { count: summary.added }),
        t("addSummaryDuplicates", { count: summary.duplicates }),
        t("addSummaryInvalid", { count: summary.invalid }),
      ];
      notify(summary.added > 0 ? "success" : "info", parts.join(" · "));
      setUrls("");
      setPreview(null);
      onChanged();
    } catch (error) {
      notify("error", `${t("actionFailed")}: ${String(error)}`);
    } finally {
      setBusy(false);
    }
  }, [urls, buildOptions, notify, t, onChanged]);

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
  }, [settings.preset, settings.idmConnections, settings.template, settings.proxy, settings.rateLimit]);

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
      return item.status === "downloading" || item.status === "queued" || item.status === "paused";
    }
    if (filter === "done") return item.status === "completed";
    return true;
  });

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
          <div className="composer-title">
            <h2>{t("sectionAdd")}</h2>
            <span className={linkCount ? "link-count ready" : "link-count"}>
              {linkCount ? t("linksReady", { count: linkCount }) : t("linksEmpty")}
            </span>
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
            <div className="preview">
              {preview ? (
                <>
                  <div className="preview-head">
                    <span className={`engine-badge ${preview.engine === "idm" ? "idm" : "ytdlp"}`}>
                      {preview.engine === "idm" ? t("engineIdm") : t("engineYtdlp")}
                    </span>
                    <span className="muted small">{preview.extractor || preview.contentType || preview.fileName}</span>
                  </div>
                  <strong className="preview-title">
                    {preview.title || preview.fileName || firstUrl}
                  </strong>
                  <dl className="preview-grid">
                    <div>
                      <dt>{t("previewSize")}</dt>
                      <dd>{preview.sizeBytes ? formatBytes(preview.sizeBytes) : "—"}</dd>
                    </div>
                    <div>
                      <dt>{t("previewDuration")}</dt>
                      <dd>{preview.duration || "—"}</dd>
                    </div>
                    <div>
                      <dt>{t("previewRanges")}</dt>
                      <dd>{preview.acceptsRanges ? t("yes") : t("previewNoRanges")}</dd>
                    </div>
                    <div>
                      <dt>{t("previewHttps")}</dt>
                      <dd>{preview.requiresHttps ? t("yes") : t("no")}</dd>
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
            <div className="composer-actions">
              <button type="button" className="btn ghost" onClick={() => void inspect()} disabled={!firstUrl || previewing}>
                <Icon name="link" size={15} />
                {previewing ? t("probing") : t("probeButton")}
              </button>
              <button type="button" className="btn primary grow" onClick={() => void add()} disabled={busy || !urls.trim()}>
                <Icon name="plus" size={15} />
                {busy ? t("adding") : t("addButton")}
              </button>
            </div>
          </div>
        </div>

        <div className="options-row">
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

          <label className="mini-field">
            <span>{t("connectionsLabel")}</span>
            <input
              type="range"
              min={1}
              max={16}
              value={connections}
              onChange={(event) => setConnections(Number(event.target.value))}
            />
            <b>{connections}</b>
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
            <input
              className="text-input small-input"
              value={subtitleLangs}
              onChange={(event) => setSubtitleLangs(event.target.value)}
              placeholder="en,ar"
              aria-label={t("subtitleLangsLabel")}
              title={t("subtitleLangsHint")}
            />
          )}

          <button type="button" className="link-button" onClick={() => setAdvanced((value) => !value)}>
            {advanced ? "−" : "+"} {t("advancedOptions")}
          </button>
        </div>

        {advanced && (
          <div className="advanced-grid">
            <label className="field">
              <span className="field-label">{t("templateLabel")}</span>
              <input className="text-input" value={template} onChange={(event) => setTemplate(event.target.value)} />
              <span className="field-hint">{t("templateHint")}</span>
            </label>
            <label className="field">
              <span className="field-label">{t("proxyLabel")}</span>
              <input className="text-input" value={proxy} onChange={(event) => setProxy(event.target.value)} placeholder="socks5://127.0.0.1:1080" />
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
            <span>{formatSpeed(queueTotals.totalSpeedBps)}</span>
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

        {filtered.length === 0 ? (
          <div className="empty card">
            <Icon name="download" size={26} />
            <p>{filter === "done" ? t("queueDoneEmpty") : filter === "active" ? t("queueActiveEmpty") : t("queueEmpty")}</p>
          </div>
        ) : (
          <ul className="queue-list">
            {filtered.map((item) => {
              const live = progress[item.id];
              const downloaded = live?.downloadedBytes ?? item.downloadedBytes;
              const total = live?.totalBytes || item.totalBytes;
              const percent = total ? formatPercentOf(downloaded, total) : item.progress;
              const speed = live?.speedBps ?? item.speedBps;
              const isActive = item.status === "downloading";
              const canPause = item.status === "downloading" || item.status === "queued";
              return (
                <li key={item.id} className={`download-card card ${item.status}`}>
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
                          {item.extractor || hostOf(item.url)}
                          {item.category ? ` · ${item.category}` : ""}
                        </span>
                      </div>
                      <div className="download-meta">
                        <span className={`engine-badge ${item.engine === "idm" ? "idm" : "ytdlp"}`}>
                          {item.engine === "idm" ? t("engineIdm") : t("engineYtdlp")}
                        </span>
                        <StatusPill t={t} status={item.status} />
                      </div>
                    </div>

                    <div className="progress-row">
                      <div className="progress-track">
                        <span style={{ width: `${Math.max(0, Math.min(100, percent))}%` }} />
                      </div>
                      <span className="progress-value">{percent.toFixed(0)}%</span>
                    </div>

                    {item.engine === "idm" ? <SegmentBar progress={live} /> : null}

                    <div className="download-stats">
                      <span>{formatBytes(downloaded)} / {total ? formatBytes(total) : t("unknown")}</span>
                      {isActive && <span className="speed">{formatSpeed(speed)}</span>}
                      {isActive && <span>{item.eta ? `${t("etaLabel")} ${item.eta}` : ""}</span>}
                      {item.engine === "idm" && (live?.connectionsActive ?? item.connections) > 0 && (
                        <span>{live?.connectionsActive ?? item.connections} {t("segmentsLabel")}</span>
                      )}
                      {item.status === "error" && <span className="error-text" title={item.error}>{item.error}</span>}
                      <span className="spacer" />
                      <Sparkline values={sparklines[item.id] ?? []} />
                    </div>

                    <div className="download-actions">
                      {canPause && (
                        <button type="button" className="btn ghost small" onClick={() => void act(() => api.pauseDownload(item.id))}>
                          <Icon name="pause" size={13} />
                          {t("pause")}
                        </button>
                      )}
                      {item.status === "paused" && (
                        <button type="button" className="btn ghost small" onClick={() => void act(() => api.resumeDownload(item.id))}>
                          {t("resume")}
                        </button>
                      )}
                      {(item.status === "error" || item.status === "canceled") && (
                        <button type="button" className="btn ghost small" onClick={() => void act(() => api.retryDownload(item.id))}>
                          {t("retry")}
                        </button>
                      )}
                      {item.status === "completed" && item.filePath && (
                        <>
                          {PLAYABLE_RE.test(item.filePath) && (
                            <button type="button" className="btn primary small" onClick={() => onPlay(item.id)}>
                              <Icon name="play" size={13} />
                              {t("playInApp")}
                            </button>
                          )}
                          <button type="button" className="btn ghost small" onClick={() => void act(() => api.openDownloadedFile(item.id))}>
                            {t("openFile")}
                          </button>
                          <button type="button" className="btn ghost small" onClick={() => void act(() => api.revealInFolder(item.id))}>
                            {t("revealFolder")}
                          </button>
                        </>
                      )}
                      <button type="button" className="btn ghost small" onClick={() => void copy(item.url)}>
                        {t("copyUrl")}
                      </button>
                      <button type="button" className="btn subtle small danger-text" onClick={() => setPendingRemove(item)}>
                        {t("remove")}
                      </button>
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
