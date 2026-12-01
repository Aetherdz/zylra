import { useEffect, useRef, useState } from "react";
import { api, isTauri } from "../api";
import { formatPercent } from "../format";
import type { TFunction } from "../i18n";
import type {
  AddSummary,
  DownloadItem,
  DownloadOptions,
  Preset,
  Settings,
  SponsorBlockMode,
} from "../types";

interface Props {
  t: TFunction;
  settings: Settings;
  items: DownloadItem[];
  onChanged: () => void;
  notify: (kind: "info" | "error" | "success", text: string) => void;
}

const PRESETS: Preset[] = ["best", "audio", "720p", "1080p"];

function presetLabel(t: TFunction, preset: Preset): string {
  switch (preset) {
    case "best":
      return t("presetBest");
    case "audio":
      return t("presetAudio");
    case "720p":
      return t("preset720");
    case "1080p":
      return t("preset1080");
  }
}

function statusLabel(t: TFunction, status: DownloadItem["status"]): string {
  switch (status) {
    case "queued":
      return t("statusQueued");
    case "downloading":
      return t("statusDownloading");
    case "paused":
      return t("statusPaused");
    case "completed":
      return t("statusCompleted");
    case "error":
      return t("statusError");
    case "canceled":
      return t("statusCanceled");
  }
}

function errorText(t: TFunction, error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  if (message === "backend-unavailable") return t("backendUnavailable");
  return `${t("actionFailed")}: ${message}`;
}

export function DownloadsView({
  t,
  settings,
  items,
  onChanged,
  notify,
}: Props) {
  const [urls, setUrls] = useState("");
  const [preset, setPreset] = useState<Preset>(settings.preset);
  const [template, setTemplate] = useState(settings.template);
  const [concurrentFragments, setConcurrentFragments] = useState(
    settings.concurrentFragments,
  );
  const [sponsorblockEnabled, setSponsorblockEnabled] = useState(
    settings.sponsorblockEnabled,
  );
  const [sponsorblockMode, setSponsorblockMode] = useState<SponsorBlockMode>(
    settings.sponsorblockMode,
  );
  const [sponsorblockCategories, setSponsorblockCategories] = useState(
    settings.sponsorblockCategories,
  );
  const [trimStart, setTrimStart] = useState("");
  const [trimEnd, setTrimEnd] = useState("");
  const [proxy, setProxy] = useState(settings.proxy);
  const [rateLimit, setRateLimit] = useState(settings.rateLimit);
  const [advanced, setAdvanced] = useState(false);
  const [adding, setAdding] = useState(false);
  const [summary, setSummary] = useState<AddSummary | null>(null);
  const fileInputRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    setPreset(settings.preset);
    setTemplate(settings.template);
    setConcurrentFragments(settings.concurrentFragments);
    setSponsorblockEnabled(settings.sponsorblockEnabled);
    setSponsorblockMode(settings.sponsorblockMode);
    setSponsorblockCategories(settings.sponsorblockCategories);
    setProxy(settings.proxy);
    setRateLimit(settings.rateLimit);
  }, [settings]);

  const options: DownloadOptions = {
    downloadDir: settings.downloadDir,
    preset,
    template,
    concurrentFragments,
    sponsorblockEnabled,
    sponsorblockMode,
    sponsorblockCategories,
    trimStart,
    trimEnd,
    proxy,
    rateLimit,
  };

  async function submit() {
    const list = urls
      .split(/\r?\n/)
      .map((value) => value.trim())
      .filter(Boolean);
    if (list.length === 0) {
      notify("error", t("noValidUrls"));
      return;
    }
    setAdding(true);
    setSummary(null);
    try {
      const result = await api.addDownloads(list, options);
      setSummary(result);
      if (result.added > 0) {
        setUrls("");
        notify("success", t("addSummaryAdded", { count: result.added }));
        onChanged();
      }
      if (result.duplicates > 0) {
        notify("info", t("addSummaryDuplicates", { count: result.duplicates }));
      }
      if (result.invalid > 0) {
        notify("error", t("addSummaryInvalid", { count: result.invalid }));
      }
    } catch (error) {
      notify("error", errorText(t, error));
    } finally {
      setAdding(false);
    }
  }

  async function importFile(file: File | undefined) {
    if (!file) return;
    try {
      const text = await file.text();
      const lines = text
        .split(/\r?\n/)
        .map((line) => line.trim())
        .filter(Boolean);
      setUrls((current) => {
        const merged = current.trim();
        return merged ? `${merged}\n${lines.join("\n")}` : lines.join("\n");
      });
      notify("info", t("fileImported", { count: lines.length }));
    } catch (error) {
      notify("error", errorText(t, error));
    } finally {
      if (fileInputRef.current) fileInputRef.current.value = "";
    }
  }

  async function run(action: () => Promise<void>) {
    try {
      await action();
      onChanged();
    } catch (error) {
      notify("error", errorText(t, error));
    }
  }

  async function removeItem(item: DownloadItem) {
    if (!window.confirm(t("confirmRemove"))) return;
    await run(() => api.removeDownload(item.id));
  }

  async function clearFinished() {
    if (!window.confirm(t("confirmClearFinished"))) return;
    await run(async () => {
      const count = await api.clearFinished();
      if (count > 0) notify("info", t("clearedCount", { count }));
    });
  }

  return (
    <div className="stack">
      <section className="panel">
        <div className="panel-heading">
          <div>
            <h2>{t("sectionAdd")}</h2>
            <p className="muted">{t("addHint")}</p>
          </div>
          <div className="row wrap">
            <label className="button secondary file-button">
              {t("importTxt")}
              <input
                ref={fileInputRef}
                type="file"
                accept=".txt,text/plain"
                onChange={(event) => importFile(event.currentTarget.files?.[0])}
              />
            </label>
          </div>
        </div>

        <label className="field">
          <span>{t("urlsLabel")}</span>
          <textarea
            value={urls}
            onChange={(event) => setUrls(event.currentTarget.value)}
            placeholder={t("urlsPlaceholder")}
            rows={5}
            spellCheck={false}
            dir="ltr"
          />
        </label>

        <div className="grid two">
          <label className="field">
            <span>{t("presetLabel")}</span>
            <select
              value={preset}
              onChange={(event) => setPreset(event.currentTarget.value as Preset)}
            >
              {PRESETS.map((value) => (
                <option key={value} value={value}>
                  {presetLabel(t, value)}
                </option>
              ))}
            </select>
          </label>
          <div className="field">
            <span>{t("downloadFolderLabel")}</span>
            <div className="readonly" dir="ltr">
              {settings.downloadDir || t("none")}
            </div>
          </div>
        </div>

        <button
          type="button"
          className="button link"
          aria-expanded={advanced}
          onClick={() => setAdvanced((value) => !value)}
        >
          {advanced ? "▾" : "▸"} {t("advancedOptions")}
        </button>

        {advanced && (
          <div className="advanced">
            <label className="field">
              <span>{t("templateLabel")}</span>
              <input
                value={template}
                onChange={(event) => setTemplate(event.currentTarget.value)}
                dir="ltr"
              />
              <small className="muted">{t("templateHint")}</small>
            </label>

            <div className="grid two">
              <label className="field">
                <span>{t("concurrentFragmentsLabel")}</span>
                <input
                  type="number"
                  min={1}
                  max={32}
                  value={concurrentFragments}
                  onChange={(event) =>
                    setConcurrentFragments(Number(event.currentTarget.value))
                  }
                />
                <small className="muted">{t("concurrentFragmentsHint")}</small>
              </label>
              <div className="field">
                <span>{t("sponsorblockLabel")}</span>
                <label className="check">
                  <input
                    type="checkbox"
                    checked={sponsorblockEnabled}
                    onChange={(event) =>
                      setSponsorblockEnabled(event.currentTarget.checked)
                    }
                  />
                  {t("sponsorblockEnabledLabel")}
                </label>
              </div>
            </div>

            {sponsorblockEnabled && (
              <div className="grid two">
                <label className="field">
                  <span>{t("sponsorblockModeLabel")}</span>
                  <select
                    value={sponsorblockMode}
                    onChange={(event) =>
                      setSponsorblockMode(
                        event.currentTarget.value as SponsorBlockMode,
                      )
                    }
                  >
                    <option value="mark">{t("sponsorblockMark")}</option>
                    <option value="remove">{t("sponsorblockRemove")}</option>
                  </select>
                </label>
                <label className="field">
                  <span>{t("sponsorblockCategoriesLabel")}</span>
                  <input
                    value={sponsorblockCategories}
                    onChange={(event) =>
                      setSponsorblockCategories(event.currentTarget.value)
                    }
                    dir="ltr"
                  />
                  <small className="muted">{t("sponsorblockCategoriesHint")}</small>
                </label>
              </div>
            )}

            <div className="grid three">
              <label className="field">
                <span>{t("trimStartLabel")}</span>
                <input
                  value={trimStart}
                  onChange={(event) => setTrimStart(event.currentTarget.value)}
                  placeholder="00:00:10"
                  dir="ltr"
                />
              </label>
              <label className="field">
                <span>{t("trimEndLabel")}</span>
                <input
                  value={trimEnd}
                  onChange={(event) => setTrimEnd(event.currentTarget.value)}
                  placeholder="00:01:00"
                  dir="ltr"
                />
              </label>
              <div className="field">
                <span>{t("trimLabel")}</span>
                <small className="muted">{t("trimHint")}</small>
              </div>
            </div>

            <div className="grid two">
              <label className="field">
                <span>{t("proxyLabel")}</span>
                <input
                  value={proxy}
                  onChange={(event) => setProxy(event.currentTarget.value)}
                  placeholder="socks5://127.0.0.1:1080"
                  dir="ltr"
                />
                <small className="muted">{t("proxyHint")}</small>
              </label>
              <label className="field">
                <span>{t("rateLimitLabel")}</span>
                <input
                  value={rateLimit}
                  onChange={(event) => setRateLimit(event.currentTarget.value)}
                  placeholder="2M"
                  dir="ltr"
                />
                <small className="muted">{t("rateLimitHint")}</small>
              </label>
            </div>
          </div>
        )}

        <div className="row end">
          <button
            type="button"
            className="button primary"
            onClick={submit}
            disabled={adding || !isTauri}
          >
            {adding ? t("adding") : t("addButton")}
          </button>
        </div>

        {summary && summary.results.length > 0 && (
          <div className="results">
            {summary.results.map((result, index) => (
              <div
                key={`${result.url}-${index}`}
                className={`result ${result.status}`}
              >
                <strong>
                  {result.status === "added"
                    ? t("resultAdded")
                    : result.status === "duplicate"
                      ? t("resultDuplicate")
                      : t("resultInvalid")}
                </strong>
                <span dir="ltr">{result.url}</span>
                {result.message && <small>{result.message}</small>}
              </div>
            ))}
          </div>
        )}
      </section>

      <section className="panel">
        <div className="panel-heading">
          <div>
            <h2>{t("sectionQueue")}</h2>
            <p className="muted">
              {items.length === 0 ? t("queueEmpty") : items.length}
            </p>
          </div>
          <button
            type="button"
            className="button secondary"
            onClick={clearFinished}
            disabled={!isTauri}
          >
            {t("clearFinished")}
          </button>
        </div>

        {items.length === 0 ? (
          <div className="empty">{t("queueEmpty")}</div>
        ) : (
          <ul className="queue">
            {items.map((item) => (
              <li key={item.id} className={`queue-item status-${item.status}`}>
                <div className="queue-main">
                  <div className="queue-title">
                    <span className="badge">{statusLabel(t, item.status)}</span>
                    <strong>{item.title || t("unknownTitle")}</strong>
                  </div>
                  <span className="url" dir="ltr">
                    {item.url}
                  </span>
                  <div className="progress-track" aria-hidden="true">
                    <div
                      className="progress-fill"
                      style={{ inlineSize: `${Math.max(0, Math.min(100, item.progress))}%` }}
                    />
                  </div>
                  <div className="metrics">
                    <span>
                      <b>{t("progressLabel")}</b>{" "}
                      <span className="ltr-nums">{formatPercent(item.progress)}</span>
                    </span>
                    <span>
                      <b>{t("speedLabel")}</b>{" "}
                      <span className="ltr-nums">{item.speed || t("noSpeed")}</span>
                    </span>
                    <span>
                      <b>{t("etaLabel")}</b>{" "}
                      <span className="ltr-nums">{item.eta || t("noEta")}</span>
                    </span>
                    <span>
                      <b>{t("fragmentsLabel")}</b>{" "}
                      <span className="ltr-nums">
                        {item.fragmentIndex !== null && item.fragmentCount !== null
                          ? `${item.fragmentIndex}/${item.fragmentCount}`
                          : t("noEta")}
                      </span>
                    </span>
                    <span>
                      <b>{t("presetLabel")}</b>{" "}
                      {presetLabel(t, (item.preset as Preset) || "best")}
                    </span>
                    {item.retryCount > 0 && (
                      <span>{t("retryCountLabel", { count: item.retryCount })}</span>
                    )}
                  </div>
                  {item.filePath && (
                    <div className="file-path">
                      <b>{t("savedFile")}</b>
                      <span dir="ltr">{item.filePath}</span>
                    </div>
                  )}
                  {item.error && <div className="error-box">{item.error}</div>}
                </div>
                <div className="queue-actions">
                  {(item.status === "downloading" || item.status === "queued") && (
                    <button
                      type="button"
                      className="button small"
                      onClick={() => run(() => api.pauseDownload(item.id))}
                      disabled={!isTauri}
                    >
                      {t("pause")}
                    </button>
                  )}
                  {(item.status === "paused" || item.status === "error") && (
                    <button
                      type="button"
                      className="button small primary"
                      onClick={() => run(() => api.resumeDownload(item.id))}
                      disabled={!isTauri}
                    >
                      {t("resume")}
                    </button>
                  )}
                  {item.status === "error" && (
                    <button
                      type="button"
                      className="button small"
                      onClick={() => run(() => api.retryDownload(item.id))}
                      disabled={!isTauri}
                    >
                      {t("retry")}
                    </button>
                  )}
                  <button
                    type="button"
                    className="button small danger"
                    onClick={() => removeItem(item)}
                    disabled={!isTauri}
                  >
                    {t("remove")}
                  </button>
                </div>
              </li>
            ))}
          </ul>
        )}
      </section>
    </div>
  );
}
