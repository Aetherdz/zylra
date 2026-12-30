import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import { api, isTauri, listenToolsUpdated } from "../api";
import { errorMessage } from "../errors";
import { MAX_CONNECTIONS } from "../downloadOptions";
import { formatBytes } from "../format";
import { sampleFilename, TEMPLATE_STYLES, templateForStyle } from "../filename";
import { ExtensionTeaser } from "./ExtensionTeaser";
import { Picker } from "./Picker";
import { LANGUAGES, LANGUAGE_NATIVE, LANGUAGE_SHORT, type TFunction } from "../i18n";
import type {
  AppUpdateInfo,
  Density,
  ArchiveFormat,
  ArchiveLevel,
  BinariesReport,
  Engine,
  Preset,
  RuntimeInfo,
  Settings,
  SiteProfile,
  Theme,
} from "../types";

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

const ARCHIVE_MODES = [
  { value: "batch", key: "archiveModeBatch" },
  { value: "link", key: "archiveModeLink" },
] as const;

const ENGINES: Engine[] = ["auto", "idm", "ytdlp"];

// The memory saving switch only affects the Linux WebKitGTK renderer. The
// user agent reflects the webview platform in both Tauri and browsers.
const IS_LINUX =
  typeof navigator !== "undefined" &&
  /Linux/i.test(navigator.userAgent || navigator.platform || "");

function readProfiles(raw: string): SiteProfile[] {
  try {
    const parsed = JSON.parse(raw || "[]");
    return Array.isArray(parsed) ? (parsed as SiteProfile[]) : [];
  } catch {
    return [];
  }
}

const VIDEO_CODECS: { value: Settings["videoCodec"]; key: string }[] = [
  { value: "auto", key: "videoCodecAuto" },
  { value: "h264", key: "videoCodecH264" },
  { value: "av1", key: "videoCodecAv1" },
];

const VIDEO_CONTAINERS: { value: Settings["videoContainer"]; key: string }[] = [
  { value: "auto", key: "videoContainerAuto" },
  { value: "mp4", key: "videoContainerMp4" },
  { value: "mkv", key: "videoContainerMkv" },
  { value: "webm", key: "videoContainerWebm" },
];

const COOKIE_BROWSERS: { value: string; key: string }[] = [
  { value: "", key: "settings.cookiesFromBrowser.off" },
  { value: "chrome", key: "settings.cookiesFromBrowser.chrome" },
  { value: "edge", key: "settings.cookiesFromBrowser.edge" },
  { value: "chromium", key: "settings.cookiesFromBrowser.chromium" },
  { value: "firefox", key: "settings.cookiesFromBrowser.firefox" },
  { value: "brave", key: "settings.cookiesFromBrowser.brave" },
  { value: "opera", key: "settings.cookiesFromBrowser.opera" },
  { value: "vivaldi", key: "settings.cookiesFromBrowser.vivaldi" },
  { value: "whale", key: "settings.cookiesFromBrowser.whale" },
  { value: "safari", key: "settings.cookiesFromBrowser.safari" },
];

export function SettingsView({
  t,
  settings,
  onOpenExtension,
  onSaved,
  notify,
}: {
  t: TFunction;
  settings: Settings;
  onOpenExtension: () => void;
  onSaved: (next: Settings) => void;
  notify: Notify;
}) {
  const [draft, setDraft] = useState<Settings>(settings);
  const draftRef = useRef<Settings>(settings);
  const persistedRef = useRef<Settings>(settings);
  const editVersionRef = useRef(0);
  const saveVersionRef = useRef(0);
  const pendingSavesRef = useRef(0);
  const saveQueueRef = useRef<Promise<void>>(Promise.resolve());
  const [saving, setSaving] = useState(false);
  const [binaries, setBinaries] = useState<BinariesReport | null>(null);
  const [runtime, setRuntime] = useState<RuntimeInfo | null>(null);
  const [updatingTools, setUpdatingTools] = useState(false);
  const [appUpdate, setAppUpdate] = useState<AppUpdateInfo | null>(null);
  const [checkingApp, setCheckingApp] = useState(false);
  const [installingApp, setInstallingApp] = useState(false);
  const [clearingCache, setClearingCache] = useState(false);
  const [copyingDiagnostics, setCopyingDiagnostics] = useState(false);

  // The simple view keeps the frequent choices in front; the rest stays one
  // click away in advanced mode and the choice survives restarts.
  const [advanced, setAdvanced] = useState(() => {
    try {
      return window.localStorage.getItem("zylra-settings-advanced") === "1";
    } catch {
      return false;
    }
  });
  const setAdvancedMode = useCallback((value: boolean) => {
    setAdvanced(value);
    try {
      window.localStorage.setItem("zylra-settings-advanced", value ? "1" : "0");
    } catch {
      // Storage can be unavailable; the view still switches for this visit.
    }
  }, []);

  useEffect(() => {
    persistedRef.current = settings;
    // Do not clobber optimistic draft edits or a save that is already queued.
    if (pendingSavesRef.current > 0) return;
    draftRef.current = settings;
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    if (!isTauri) return;
    void api
      .runtimeInfo()
      .then(setRuntime)
      .catch(() => undefined);
    void api
      .detectBinaries()
      .then(setBinaries)
      .catch(() => undefined);
    // Background installs and auto-updates change the toolchain under us;
    // refresh the rows quietly instead of toasting on every pass.
    let stop: (() => void) | undefined;
    void listenToolsUpdated(() => {
      void api
        .detectBinaries()
        .then(setBinaries)
        .catch(() => undefined);
    }).then((unlisten) => {
      stop = unlisten;
    });
    return () => stop?.();
  }, []);

  const patch = useCallback((changes: Partial<Settings>) => {
    const next = { ...draftRef.current, ...changes };
    draftRef.current = next;
    editVersionRef.current += 1;
    setDraft(next);
  }, []);

  // The save bar is a fixed overlay, so it only exists while something is
  // actually unsaved; a clean page keeps the content visible. Fields that save
  // themselves on click are left out, otherwise the bar flashes on every theme
  // or language change.
  const dirty = useMemo(() => {
    const pending = (value: Settings) => {
      const copy: Record<string, unknown> = { ...value };
      delete copy.theme;
      delete copy.accent;
      delete copy.density;
      delete copy.language;
      delete copy.autoUpdateTools;
      delete copy.autoInstallTools;
      return JSON.stringify(copy);
    };
    return pending(draft) !== pending(settings);
  }, [draft, settings]);

  const [profiles, setProfiles] = useState<SiteProfile[]>(() =>
    readProfiles(settings.siteProfiles),
  );

  useEffect(() => {
    setProfiles(readProfiles(settings.siteProfiles));
  }, [settings.siteProfiles]);

  const commitProfiles = useCallback(
    (next: SiteProfile[]) => {
      setProfiles(next);
      patch({ siteProfiles: JSON.stringify(next) });
    },
    [patch],
  );

  const updateProfile = useCallback(
    (id: string, changes: Partial<SiteProfile>) => {
      commitProfiles(
        profiles.map((profile) =>
          profile.id === id ? { ...profile, ...changes } : profile,
        ),
      );
    },
    [commitProfiles, profiles],
  );

  const addProfile = useCallback(() => {
    const host = window.prompt(t("profileHost"), "");
    const clean = (host ?? "").trim().toLowerCase().replace(/^www\./, "");
    if (!clean) return;
    if (!/^[a-z0-9.-]+\.[a-z]{2,}$/.test(clean)) {
      notify("error", t("profileInvalidHost"));
      return;
    }
    if (profiles.some((profile) => profile.host === clean)) return;
    commitProfiles([
      ...profiles,
      {
        id: `p${Date.now().toString(36)}`,
        host: clean,
        preset: draft.preset,
        engine: "auto",
        connections: draft.idmConnections || MAX_CONNECTIONS,
        downloadDir: draft.downloadDir,
        compress: false,
        format: draft.archiveDefaultFormat,
        level: draft.archiveDefaultLevel,
        deleteOriginals: false,
      },
    ]);
    notify("success", t("profileSaved"));
  }, [commitProfiles, draft, notify, profiles, t]);

  const save = useCallback(
    async (next: Settings) => {
      const version = ++saveVersionRef.current;
      const editVersion = editVersionRef.current;
      pendingSavesRef.current += 1;
      setSaving(true);
      const task = saveQueueRef.current.then(async () => {
        try {
          if (!isTauri) {
            persistedRef.current = next;
            onSaved(next);
            return;
          }
          const saved = await api.saveSettings(next);
          persistedRef.current = saved;
          onSaved(saved);
          // Only the newest click owns the draft; older responses must not
          // overwrite newer optimistic choices.
          if (saveVersionRef.current === version) {
            if (editVersionRef.current === editVersion) {
              draftRef.current = saved;
              setDraft(saved);
            }
            notify("success", t("settingsSaved"));
          }
        } catch (error) {
          if (saveVersionRef.current === version) {
            if (editVersionRef.current === editVersion) {
              draftRef.current = persistedRef.current;
              setDraft(persistedRef.current);
            }
            notify("error", errorMessage(t, error));
          }
        } finally {
          pendingSavesRef.current -= 1;
          if (pendingSavesRef.current === 0) setSaving(false);
        }
      });
      saveQueueRef.current = task.catch(() => undefined);
      await task;
    },
    [notify, onSaved, t],
  );

  const saveImmediate = useCallback(
    (changes: Partial<Settings>) => {
      const next = { ...draftRef.current, ...changes };
      draftRef.current = next;
      editVersionRef.current += 1;
      setDraft(next);
      void save(next);
    },
    [save],
  );

  const pickFolder = useCallback(async () => {
    if (!isTauri) return;
    try {
      const picked = await api.pickDownloadFolder();
      if (picked) {
        patch({ downloadDir: picked });
        notify("info", picked);
      }
    } catch (error) {
      notify("error", errorMessage(t, error));
    }
  }, [notify, patch]);

  // One action for the whole toolchain: install whatever is missing and fetch
  // newer builds of everything managed. yt-dlp, ffmpeg and Deno move together,
  // so the card never asks the user to pick a tool first.
  const installToolUpdates = useCallback(async () => {
    if (!isTauri) return;
    setUpdatingTools(true);
    try {
      const report = await api.updateAllTools();
      const changed = report.results
        .filter((item) => item.status === "installed" || item.status === "updated")
        .map((item) => item.name);
      const failed = report.results.find((item) => item.status === "error");
      if (failed) notify("error", `${failed.name}: ${failed.message}`);
      else
        notify(
          "success",
          changed.length
            ? t("toolsUpdatedToast", { tools: changed.join(", ") })
            : t("toolsNoUpdates"),
        );
      setBinaries(await api.detectBinaries());
    } catch (error) {
      notify("error", errorMessage(t, error));
    } finally {
      setUpdatingTools(false);
    }
  }, [notify, t]);

  const clearPlaybackCache = useCallback(async () => {
    if (!isTauri) return;
    setClearingCache(true);
    try {
      const freed = await api.clearPlaybackCache();
      notify("success", t("playerCacheCleared", { size: formatBytes(freed) }));
    } catch (error) {
      notify("error", errorMessage(t, error));
    } finally {
      setClearingCache(false);
    }
  }, [notify, t]);

  const copyDiagnostics = useCallback(async () => {
    if (!isTauri) return;
    setCopyingDiagnostics(true);
    try {
      const text = await api.diagnosticsInfo();
      await navigator.clipboard.writeText(text);
      notify("success", t("diagnosticsCopied"));
    } catch (error) {
      notify("error", errorMessage(t, error));
    } finally {
      setCopyingDiagnostics(false);
    }
  }, [notify, t]);

  const checkApp = useCallback(async () => {
    if (!isTauri) return;
    setCheckingApp(true);
    try {
      const result = await api.checkAppUpdate();
      setAppUpdate(result);
      notify(
        "info",
        result.updateAvailable
          ? t("updateReady", { version: result.latestVersion })
          : t("upToDate"),
      );
    } catch (error) {
      notify("error", errorMessage(t, error));
    } finally {
      setCheckingApp(false);
    }
  }, [notify, t]);

  const installApp = useCallback(async () => {
    if (!isTauri || !appUpdate) return;
    if (!appUpdate.canAutoInstall) {
      try {
        await api.openExternalUrl(appUpdate.releaseUrl);
      } catch (error) {
        notify("error", errorMessage(t, error));
      }
      return;
    }
    setInstallingApp(true);
    try {
      const result = await api.installAppUpdate();
      notify("success", result.message || t("updateInstalled"));
    } catch (error) {
      notify("error", errorMessage(t, error));
    } finally {
      setInstallingApp(false);
    }
  }, [appUpdate, notify, t]);

  const resolvedTemplate = templateForStyle(draft.templateStyle, draft.template);
  const templatePreview = useMemo(
    () =>
      sampleFilename({
        template: resolvedTemplate,
        preview: null,
        mode: "auto",
        videoFormatId: "",
        audioFormatId: "",
        container: draft.videoContainer,
        sampleTitle: t("filenameSampleTitle"),
        sampleUploader: t("filenameSampleUploader"),
      }),
    [resolvedTemplate, draft.videoContainer, t],
  );

  const toolsReady = Boolean(binaries?.ytDlp.found && binaries?.ffmpeg.found);

  return (
    <div className="view settings-view">
      <div className="settings-grid">
        <div className="settings-mode card">
          <div className="settings-mode-copy">
            <span className="eyebrow">{t("settingsModeLabel")}</span>
            <strong>{advanced ? t("settingsModeAdvanced") : t("settingsModeBasic")}</strong>
            <span className="muted small">
              {advanced ? t("settingsModeAdvancedHint") : t("settingsModeBasicHint")}
            </span>
          </div>
          <div
            className="segmented settings-mode-switch"
            role="group"
            aria-label={t("settingsModeLabel")}
          >
            <button
              type="button"
              className={!advanced ? "active" : ""}
              aria-pressed={!advanced}
              onClick={() => setAdvancedMode(false)}
            >
              {t("settingsModeBasic")}
            </button>
            <button
              type="button"
              className={advanced ? "active" : ""}
              aria-pressed={advanced}
              onClick={() => setAdvancedMode(true)}
            >
              {t("settingsModeAdvanced")}
            </button>
          </div>
        </div>

        <section className="card settings-card">
          <header>
            <h2>{t("appearanceTitle")}</h2>
          </header>

          <div className="field">
            <span className="field-label">{t("themeLabel")}</span>
            <div className="segmented wide">
              {(["light", "dark"] as Theme[]).map((value) => (
                <button
                  key={value}
                  type="button"
                  className={draft.theme === value ? "active" : ""}
                  aria-pressed={draft.theme === value}
                  onClick={() => saveImmediate({ theme: value })}
                >
                  {value === "dark" ? t("themeDark") : t("themeLight")}
                </button>
              ))}
            </div>
          </div>

          <div className="field">
            <span className="field-label">{t("densityLabel")}</span>
            <div className="segmented wide">
              {(["comfortable", "compact"] as Density[]).map((value) => (
                <button
                  key={value}
                  type="button"
                  className={draft.density === value ? "active" : ""}
                  onClick={() => saveImmediate({ density: value })}
                >
                  {value === "compact" ? t("densityCompact") : t("densityComfortable")}
                </button>
              ))}
            </div>
            <span className="field-hint">{t("densityHint")}</span>
          </div>

          <div className="field">
            <span className="field-label">{t("languageTitle")}</span>
            <div
              className="language-grid"
              role="group"
              aria-label={t("languageTitle")}
            >
              {LANGUAGES.map((value) => (
                <button
                  key={value}
                  type="button"
                  className={
                    draft.language === value ? "language-card active" : "language-card"
                  }
                  aria-pressed={draft.language === value}
                  onClick={() => saveImmediate({ language: value })}
                >
                  <span className="language-card-name" lang={value}>
                    {LANGUAGE_NATIVE[value]}
                  </span>
                  <span className="language-card-code" dir="ltr">
                    {LANGUAGE_SHORT[value]}
                  </span>
                  <span className="language-card-check" aria-hidden="true">
                    {draft.language === value ? (
                      <svg
                        viewBox="0 0 24 24"
                        width="12"
                        height="12"
                        fill="none"
                        stroke="currentColor"
                        strokeWidth="2.6"
                        strokeLinecap="round"
                        strokeLinejoin="round"
                      >
                        <path d="m5 12.5 4.5 4.5L19 7" />
                      </svg>
                    ) : null}
                  </span>
                </button>
              ))}
            </div>
            <span className="field-hint">{t("languageHint")}</span>
          </div>
        </section>

        <section className="card settings-card">
          <header>
            <h2>{t("downloadsTitle")}</h2>
          </header>

          <label className="field">
            <span className="field-label">{t("downloadFolderLabel")}</span>
            <div className="inline-field">
              <input
                className="text-input mono"
                value={draft.downloadDir}
                onChange={(event) => patch({ downloadDir: event.target.value })}
                dir="ltr"
              />
              <button type="button" className="btn ghost" onClick={() => void pickFolder()}>
                {t("pickFolder")}
              </button>
            </div>
            <span className="field-hint">{t("downloadFolderHint")}</span>
          </label>

          <label className="switch-row">
            <span>{t("smartCategories")}</span>
            <input
              type="checkbox"
              checked={draft.smartCategories}
              onChange={(event) => patch({ smartCategories: event.target.checked })}
            />
          </label>
          <span className="field-hint">{t("smartCategoriesHint")}</span>
        </section>

        <section className="card settings-card">
          <header>
            <h2>{t("behaviorTitle")}</h2>
          </header>
          <label className="switch-row">
            <span>{t("pasteStartsDownload")}</span>
            <input type="checkbox" checked={draft.pasteStartsDownload} onChange={(event) => patch({ pasteStartsDownload: event.target.checked })} />
          </label>
          <span className="field-hint">{t("pasteStartsDownloadHint")}</span>
          <label className="switch-row">
            <span>{t("clipboardWatch")}</span>
            <input type="checkbox" checked={draft.clipboardWatch} onChange={(event) => patch({ clipboardWatch: event.target.checked })} />
          </label>
          <span className="field-hint">{t("clipboardWatchHint")}</span>
          <label className="switch-row">
            <span>{t("runInBackground")}</span>
            <input type="checkbox" checked={draft.runInBackground} onChange={(event) => patch({ runInBackground: event.target.checked })} />
          </label>
          <span className="field-hint">{t("runInBackgroundHint")}</span>
          {IS_LINUX && (
            <>
              <label className="switch-row">
                <span>{t("settings.memorySavingMode")}</span>
                <input
                  type="checkbox"
                  checked={draft.memorySavingMode}
                  onChange={(event) => patch({ memorySavingMode: event.target.checked })}
                />
              </label>
              <span className="field-hint">{t("settings.memorySavingModeHint")}</span>
            </>
          )}
          <label className="switch-row">
            <span>{t("minimizeToTray")}</span>
            <input type="checkbox" checked={draft.minimizeToTray} onChange={(event) => patch({ minimizeToTray: event.target.checked })} />
          </label>
          <label className="switch-row">
            <span>{t("notifyOnComplete")}</span>
            <input type="checkbox" checked={draft.notifyOnComplete} onChange={(event) => patch({ notifyOnComplete: event.target.checked })} />
          </label>
          <label className="switch-row">
            <span>{t("autoCheckUpdates")}</span>
            <input type="checkbox" checked={draft.autoCheckAppUpdates} onChange={(event) => patch({ autoCheckAppUpdates: event.target.checked })} />
          </label>
        </section>


        {advanced && (
          <>
            <div className="settings-advanced-head">
              <h2>{t("advancedOptions")}</h2>
              <p className="muted small">{t("advancedSectionHint")}</p>
            </div>
        <section className="card settings-card">
          <header>
            <h2>{t("downloadDefaultsTitle")}</h2>
            <p className="muted small">{t("downloadDefaultsHint")}</p>
          </header>

          <label className="field">
            <span className="field-label">{t("defaultPresetLabel")}</span>
            <Picker
              value={draft.preset}
              options={PRESETS.map((item) => ({
                value: item.value,
                label: t(item.key as Parameters<TFunction>[0]),
              }))}
              onChange={(value) => patch({ preset: value as Preset })}
              ariaLabel={t("defaultPresetLabel")}
            />
          </label>

          <label className="field">
            <span className="field-label">{t("templateStyleLabel")}</span>
            <Picker
              value={draft.templateStyle}
              options={TEMPLATE_STYLES.map((entry) => ({
                value: entry.value,
                label: t(entry.key),
              }))}
              onChange={(value) =>
                patch({ templateStyle: value as Settings["templateStyle"] })
              }
              ariaLabel={t("templateStyleLabel")}
            />
            <span className="field-hint">{t("templateStyleHint")}</span>
          </label>

          <label className="field">
            <span className="field-label">
              {draft.templateStyle === "custom"
                ? t("templateLabel")
                : t("templateResolvedLabel")}
            </span>
            <input
              className="text-input mono"
              value={resolvedTemplate}
              readOnly={draft.templateStyle !== "custom"}
              onChange={(event) => patch({ template: event.target.value })}
              dir="ltr"
            />
            <span className="field-hint">{t("templateHint")}</span>
          </label>

          <div className="field filename-preview">
            <span className="field-label">{t("filenamePreviewLabel")}</span>
            <code className="filename-preview-value" dir="auto" title={templatePreview}>
              {templatePreview}
            </code>
            <span className="field-hint">{t("filenamePreviewHint")}</span>
          </div>

          <label className="field">
            <span className="field-label">
              {t("connectionsLabel")}{" "}
              <b className="range-value">
                {draft.idmConnections === 0
                  ? t("connectionsAuto")
                  : draft.idmConnections}
              </b>
            </span>
            <input
              type="range"
              min={0}
              max={MAX_CONNECTIONS}
              value={draft.idmConnections}
              onChange={(event) =>
                patch({ idmConnections: Number(event.target.value) })
              }
            />
            <span className="field-hint">{t("connectionsHint")}</span>
          </label>

          <label className="field">
            <span className="field-label">
              {t("maxConcurrentLabel")} <b className="range-value">{draft.maxConcurrentDownloads}</b>
            </span>
            <input type="range" min={1} max={6} value={draft.maxConcurrentDownloads} onChange={(event) => patch({ maxConcurrentDownloads: Number(event.target.value) })} />
            <span className="field-hint">{t("maxConcurrentHint")}</span>
          </label>

          <label className="field">
            <span className="field-label">
              {t("concurrentFragmentsLabel")} <b className="range-value">{draft.concurrentFragments}</b>
            </span>
            <input type="range" min={1} max={32} value={draft.concurrentFragments} onChange={(event) => patch({ concurrentFragments: Number(event.target.value) })} />
            <span className="field-hint">{t("concurrencySettingsHint")}</span>
          </label>
        </section>
        <section className="card settings-card">
          <header>
            <h2>{t("mediaDefaultsTitle")}</h2>
            <p className="muted small">{t("mediaDefaultsHint")}</p>
          </header>

          <label className="field">
            <span className="field-label">{t("videoCodecLabel")}</span>
            <Picker
              value={draft.videoCodec}
              options={VIDEO_CODECS.map((entry) => ({
                value: entry.value,
                label: t(entry.key as Parameters<TFunction>[0]),
              }))}
              onChange={(value) => {
                const next = value as Settings["videoCodec"];
                patch({
                  videoCodec: next,
                  ...(next === "h264" && draft.videoContainer === "webm"
                    ? { videoContainer: "mp4" as Settings["videoContainer"] }
                    : {}),
                });
              }}
              ariaLabel={t("videoCodecLabel")}
            />
            <span className="field-hint">{t("videoCodecHint")}</span>
          </label>

          <label className="field">
            <span className="field-label">{t("videoContainerLabel")}</span>
            <Picker
              value={draft.videoContainer}
              options={VIDEO_CONTAINERS.map((entry) => ({
                value: entry.value,
                label: t(entry.key as Parameters<TFunction>[0]),
              }))}
              onChange={(value) => {
                const next = value as Settings["videoContainer"];
                patch({
                  videoContainer: next,
                  ...(next === "webm" && draft.videoCodec === "h264"
                    ? { videoCodec: "auto" as Settings["videoCodec"] }
                    : {}),
                });
              }}
              ariaLabel={t("videoContainerLabel")}
            />
            <span className="field-hint">{t("videoContainerHint")}</span>
          </label>

          <label className="switch-row">
            <span>{t("embedMetadataLabel")}</span>
            <input
              type="checkbox"
              checked={draft.embedMetadata}
              onChange={(event) => patch({ embedMetadata: event.target.checked })}
            />
          </label>
          <span className="field-hint">{t("embedMetadataHint")}</span>

          <label className="switch-row">
            <span>{t("embedThumbnailLabel")}</span>
            <input
              type="checkbox"
              checked={draft.embedThumbnail}
              onChange={(event) => patch({ embedThumbnail: event.target.checked })}
            />
          </label>
          <span className="field-hint">{t("embedThumbnailHint")}</span>
        </section>
        <section className="card settings-card">
          <header>
            <h2>{t("packSectionTitle")}</h2>
            <p className="muted small">{t("packSectionHint")}</p>
          </header>

          <label className="field">
            <span className="field-label">{t("packDefaultFormat")}</span>
            <Picker
              value={draft.archiveDefaultFormat}
              options={ARCHIVE_FORMATS}
              onChange={(value) =>
                patch({ archiveDefaultFormat: value as ArchiveFormat })
              }
              ariaLabel={t("packDefaultFormat")}
            />
          </label>

          <label className="field">
            <span className="field-label">{t("packDefaultMode")}</span>
            <Picker
              value={draft.archiveDefaultMode}
              options={ARCHIVE_MODES.map((entry) => ({
                value: entry.value,
                label: t(entry.key as Parameters<TFunction>[0]),
              }))}
              onChange={(value) =>
                patch({ archiveDefaultMode: value as Settings["archiveDefaultMode"] })
              }
              ariaLabel={t("packDefaultMode")}
            />
          </label>

          <label className="field">
            <span className="field-label">{t("packDefaultLevel")}</span>
            <Picker
              value={draft.archiveDefaultLevel}
              options={ARCHIVE_LEVELS.map((entry) => ({
                value: entry.value,
                label: t(entry.key as Parameters<TFunction>[0]),
              }))}
              onChange={(value) =>
                patch({ archiveDefaultLevel: value as ArchiveLevel })
              }
              ariaLabel={t("packDefaultLevel")}
            />
          </label>

          <label className="field">
            <span className="field-label">{t("packNameDefault")}</span>
            <input
              className="text-input mono"
              dir="ltr"
              value={draft.archiveNameTemplate}
              onChange={(event) => patch({ archiveNameTemplate: event.target.value })}
            />
            <span className="field-hint">{t("archiveNameHint")}</span>
          </label>

          <label className="field">
            <span className="field-label">{t("packSplitDefault")}</span>
            <input
              className="text-input"
              dir="ltr"
              placeholder="2GB"
              value={draft.archiveSplitSize}
              onChange={(event) => patch({ archiveSplitSize: event.target.value })}
            />
            <span className="field-hint">{t("archiveSplitHint")}</span>
          </label>

          <label className="checkbox">
            <input
              type="checkbox"
              checked={draft.archiveDeleteOriginals}
              onChange={(event) => patch({ archiveDeleteOriginals: event.target.checked })}
            />
            <span>{t("packDeleteDefault")}</span>
          </label>

          <label className="checkbox">
            <input
              type="checkbox"
              checked={draft.archiveVerify}
              onChange={(event) => patch({ archiveVerify: event.target.checked })}
            />
            <span>{t("packVerifyLabel")}</span>
          </label>
          <span className="field-hint">{t("packVerifyHint")}</span>
        </section>
        <section className="card settings-card">
          <header>
            <h2>{t("profilesTitle")}</h2>
            <p className="muted small">{t("profilesHint")}</p>
          </header>

          {profiles.length === 0 ? (
            <p className="muted small">{t("profilesEmpty")}</p>
          ) : (
            <ul className="profile-list">
              {profiles.map((profile) => (
                <li key={profile.id} className="profile-row">
                  <div className="profile-row-head">
                    <input
                      className="text-input mono"
                      dir="ltr"
                      value={profile.host}
                      onChange={(event) =>
                        updateProfile(profile.id, {
                          host: event.target.value.trim().toLowerCase(),
                        })
                      }
                      aria-label={t("profileHost")}
                    />
                    <button
                      type="button"
                      className="btn subtle small danger-text"
                      onClick={() =>
                        commitProfiles(profiles.filter((entry) => entry.id !== profile.id))
                      }
                    >
                      {t("profileRemove")}
                    </button>
                  </div>
                  <div className="profile-row-grid">
                    <Picker
                      value={profile.preset}
                      options={PRESETS.map((item) => ({
                        value: item.value,
                        label: t(item.key as Parameters<TFunction>[0]),
                      }))}
                      onChange={(value) =>
                        updateProfile(profile.id, { preset: value as Preset })
                      }
                      ariaLabel={t("presetLabel")}
                    />
                    <Picker
                      value={profile.engine}
                      options={ENGINES.map((value) => ({
                        value,
                        label:
                          value === "auto"
                            ? t("engineAuto")
                            : value === "idm"
                              ? t("engineIdm")
                              : t("engineYtdlp"),
                      }))}
                      onChange={(value) =>
                        updateProfile(profile.id, { engine: value as Engine })
                      }
                      ariaLabel={t("engineLabel")}
                    />
                    <Picker
                      value={profile.format}
                      options={ARCHIVE_FORMATS}
                      onChange={(value) =>
                        updateProfile(profile.id, { format: value as ArchiveFormat })
                      }
                      ariaLabel={t("archiveFormatLabel")}
                    />
                    <Picker
                      value={profile.level}
                      options={ARCHIVE_LEVELS.map((entry) => ({
                        value: entry.value,
                        label: t(entry.key as Parameters<TFunction>[0]),
                      }))}
                      onChange={(value) =>
                        updateProfile(profile.id, { level: value as ArchiveLevel })
                      }
                      ariaLabel={t("archiveLevelLabel")}
                    />
                    <label className="mini-field">
                      <span>{t("connectionsLabel")}</span>
                      <input
                        type="range"
                        min={1}
                        max={MAX_CONNECTIONS}
                        value={profile.connections || MAX_CONNECTIONS}
                        onChange={(event) =>
                          updateProfile(profile.id, {
                            connections: Number(event.target.value),
                          })
                        }
                      />
                      <b>{profile.connections || MAX_CONNECTIONS}</b>
                    </label>
                    <label className="checkbox">
                      <input
                        type="checkbox"
                        checked={profile.compress}
                        onChange={(event) =>
                          updateProfile(profile.id, { compress: event.target.checked })
                        }
                      />
                      <span>{t("archiveLabel")}</span>
                    </label>
                  </div>
                </li>
              ))}
            </ul>
          )}

          <div className="profiles-actions">
            <button type="button" className="btn ghost small" onClick={addProfile}>
              {t("profileAdd")}
            </button>
            <span className="field-hint">{t("profileApplyHint")}</span>
          </div>
        </section>
        <section className="card settings-card">
          <header>
            <h2>{t("networkTitle")}</h2>
          </header>
          <label className="field">
            <span className="field-label">{t("proxyLabel")}</span>
            <input className="text-input mono" value={draft.proxy} onChange={(event) => patch({ proxy: event.target.value })} placeholder="socks5://127.0.0.1:1080" dir="ltr" />
            <span className="field-hint">{t("proxyHint")}</span>
          </label>
          <label className="field">
            <span className="field-label">{t("rateLimitLabel")}</span>
            <input className="text-input mono" value={draft.rateLimit} onChange={(event) => patch({ rateLimit: event.target.value })} placeholder="2M" dir="ltr" />
            <span className="field-hint">{t("rateLimitHint")}</span>
          </label>
          <label className="field">
            <span className="field-label">{t("turtleSpeedLabel")}</span>
            <input className="text-input mono" value={draft.turtleRateLimit} onChange={(event) => patch({ turtleRateLimit: event.target.value })} placeholder="256K" dir="ltr" />
            <span className="field-hint">{t("turtleHint")}</span>
          </label>
          <label className="field">
            <span className="field-label">{t("settings.cookiesFromBrowser")}</span>
            <select
              className="text-input"
              value={draft.cookiesFromBrowser}
              onChange={(event) => patch({ cookiesFromBrowser: event.target.value })}
            >
              {COOKIE_BROWSERS.map((item) => (
                <option key={item.value} value={item.value}>
                  {t(item.key as Parameters<TFunction>[0])}
                </option>
              ))}
            </select>
            <span className="field-hint">{t("settings.cookiesFromBrowserHint")}</span>
          </label>
        </section>
        <section className="card settings-card">
          <header>
            <h2>{t("ytdlpTitle")}</h2>
            <span className={`muted small${toolsReady ? " ok-text" : ""}`}>
              {toolsReady ? t("toolsReady") : t("toolsMissingShort")}
            </span>
          </header>
          <div className="tool-list">
            {binaries ? (
              [binaries.ytDlp, binaries.ffmpeg, binaries.deno].map((tool) => (
                <div key={tool.name} className="tool-row">
                  <span className={tool.found ? "tool-dot found" : "tool-dot"} />
                  <div className="tool-info">
                    <strong>{tool.name}</strong>
                    <span className="muted small" title={tool.path ?? ""}>
                      {tool.version || (tool.found ? t("toolFound") : t("toolMissing"))}
                    </span>
                  </div>
                </div>
              ))
            ) : (
              <p className="muted small">{t("binariesHint")}</p>
            )}
          </div>
          <div className="update-box">
            <label className="switch-row">
              <span>{t("autoUpdateTools")}</span>
              <input
                type="checkbox"
                checked={draft.autoUpdateTools}
                onChange={(event) => {
                  const enabled = event.target.checked;
                  // One switch owns the whole background story: installs and
                  // updates stay together so the app never downloads tools
                  // behind the back of someone who turned this off.
                  saveImmediate({ autoUpdateTools: enabled, autoInstallTools: enabled });
                  // Catch up right away instead of waiting for the next launch.
                  if (enabled) void installToolUpdates();
                }}
              />
            </label>
            <span className="field-hint">{t("autoUpdateToolsHint")}</span>
            <div className="update-actions">
              <button
                type="button"
                className="btn primary small"
                onClick={() => void installToolUpdates()}
                disabled={updatingTools}
              >
                {updatingTools ? t("updatingAllTools") : t("toolsUpdateButton")}
              </button>
            </div>
          </div>
          <p className="field-hint">{t("managedOnlyNote")}</p>
        </section>
        <ExtensionTeaser t={t} onOpen={onOpenExtension} />
        <section className="card settings-card">
          <header>
            <h2>{t("playerCacheClear")}</h2>
          </header>
          <span className="field-hint">{t("playerCacheClearHint")}</span>
          <div className="update-actions">
            <button
              type="button"
              className="btn ghost small"
              onClick={() => void clearPlaybackCache()}
              disabled={clearingCache}
            >
              {t("playerCacheClear")}
            </button>
          </div>
        </section>
        <section className="card settings-card">
          <header>
            <h2>{t("appUpdateTitle")}</h2>
            <button type="button" className="btn ghost small" onClick={() => void checkApp()} disabled={checkingApp}>
              {checkingApp ? t("checkingUpdates") : t("checkAppUpdate")}
            </button>
          </header>
          <div className="update-meta">
            <span className="muted small">{t("currentVersion")}</span>
            <strong>{runtime?.version || appUpdate?.currentVersion || "—"}</strong>
            {appUpdate && (
              <span className="muted small">
                {t("latestVersion")}: {appUpdate.latestVersion}
              </span>
            )}
          </div>
          {appUpdate?.updateAvailable && (
            <>
              <div className="release-notes">
                <span className="eyebrow">{t("updateNotes")}</span>
                <p>{appUpdate.releaseNotes || "—"}</p>
              </div>
              <div className="update-actions">
                <button type="button" className="btn primary small" onClick={() => void installApp()} disabled={installingApp}>
                  {installingApp
                    ? t("installingUpdate")
                    : appUpdate.canAutoInstall
                      ? t("installUpdate")
                      : t("openRelease")}
                </button>
              </div>
            </>
          )}
          <p className="field-hint">{t("aboutHint")}</p>
        </section>
          </>
        )}
        <section className="card settings-card">
          <header>
            <h2>{t("diagnosticsTitle")}</h2>
          </header>
          <p className="field-hint">{t("diagnosticsHint")}</p>
          <div className="update-actions">
            <button
              type="button"
              className="btn ghost small"
              onClick={() => void copyDiagnostics()}
              disabled={copyingDiagnostics}
            >
              {copyingDiagnostics ? t("diagnosticsCopying") : t("diagnosticsCopyButton")}
            </button>
          </div>
        </section>
      </div>

      {dirty && (
        <div className="settings-savebar">
          <span className="muted small">{t("settingsSubtitle")}</span>
          <button type="button" className="btn primary" onClick={() => void save(draft)} disabled={saving}>
            {saving ? t("loading") : t("saveSettings")}
          </button>
        </div>
      )}
    </div>
  );
}
