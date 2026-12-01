import { useEffect, useState } from "react";
import { api, isTauri } from "../api";
import type { TFunction } from "../i18n";
import type {
  BinariesReport,
  Language,
  Preset,
  RuntimeInfo,
  Settings,
  SponsorBlockMode,
  ToolInfo,
  UpdateCheck,
  UpdateResult,
} from "../types";

interface Props {
  t: TFunction;
  settings: Settings;
  onSaved: (settings: Settings) => void;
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

function errorText(t: TFunction, error: unknown): string {
  const message = error instanceof Error ? error.message : String(error);
  if (message === "backend-unavailable") return t("backendUnavailable");
  return `${t("actionFailed")}: ${message}`;
}

function ToolRow({ t, tool }: { t: TFunction; tool: ToolInfo }) {
  return (
    <div className="tool-row">
      <div>
        <strong>{tool.name}</strong>
        <span className={tool.found ? "pill ok" : "pill missing"}>
          {tool.found ? t("toolFound") : t("toolMissing")}
        </span>
      </div>
      {tool.found && (
        <div className="tool-details">
          <span>
            <b>{t("toolVersion")}</b>{" "}
            <span className="ltr-nums">{tool.version || t("unknown")}</span>
          </span>
          <span className="mono" dir="ltr">
            {tool.path}
          </span>
        </div>
      )}
    </div>
  );
}

export function SettingsView({ t, settings, onSaved, notify }: Props) {
  const [draft, setDraft] = useState<Settings>(settings);
  const [runtime, setRuntime] = useState<RuntimeInfo | null>(null);
  const [binaries, setBinaries] = useState<BinariesReport | null>(null);
  const [detecting, setDetecting] = useState(false);
  const [saving, setSaving] = useState(false);
  const [check, setCheck] = useState<UpdateCheck | null>(null);
  const [checking, setChecking] = useState(false);
  const [updating, setUpdating] = useState(false);
  const [updateResult, setUpdateResult] = useState<UpdateResult | null>(null);

  useEffect(() => {
    setDraft(settings);
  }, [settings]);

  useEffect(() => {
    if (!isTauri) return;
    let cancelled = false;
    api
      .runtimeInfo()
      .then((info) => {
        if (!cancelled) setRuntime(info);
      })
      .catch(() => undefined);
    setDetecting(true);
    api
      .detectBinaries()
      .then((report) => {
        if (!cancelled) setBinaries(report);
      })
      .catch((error) => {
        if (!cancelled) notify("error", errorText(t, error));
      })
      .finally(() => {
        if (!cancelled) setDetecting(false);
      });
    return () => {
      cancelled = true;
    };
  }, [notify, t]);

  function patch<K extends keyof Settings>(key: K, value: Settings[K]) {
    setDraft((current) => ({ ...current, [key]: value }));
  }

  async function save() {
    setSaving(true);
    try {
      const saved = await api.saveSettings(draft);
      onSaved(saved);
      setDraft(saved);
      notify("success", t("settingsSaved"));
    } catch (error) {
      notify("error", errorText(t, error));
    } finally {
      setSaving(false);
    }
  }

  async function detect() {
    setDetecting(true);
    try {
      setBinaries(await api.detectBinaries());
    } catch (error) {
      notify("error", errorText(t, error));
    } finally {
      setDetecting(false);
    }
  }

  async function checkForUpdates() {
    setChecking(true);
    setUpdateResult(null);
    try {
      setCheck(await api.checkYtDlpUpdate());
    } catch (error) {
      notify("error", errorText(t, error));
    } finally {
      setChecking(false);
    }
  }

  async function installUpdate() {
    setUpdating(true);
    setUpdateResult(null);
    try {
      const result = await api.updateYtDlp();
      setUpdateResult(result);
      notify(
        "success",
        t("updateSucceeded", { path: result.backupPath || t("none") }),
      );
      await detect();
    } catch (error) {
      const message = errorText(t, error);
      setUpdateResult({
        updated: false,
        version: "",
        path: "",
        backupPath: "",
        message,
      });
      notify("error", message);
    } finally {
      setUpdating(false);
    }
  }

  return (
    <div className="stack">
      <section className="panel">
        <div className="panel-heading">
          <div>
            <h2>{t("settingsTitle")}</h2>
            <p className="muted">{t("settingsSubtitle")}</p>
          </div>
          <button
            type="button"
            className="button primary"
            onClick={save}
            disabled={saving || !isTauri}
          >
            {saving ? t("loading") : t("saveSettings")}
          </button>
        </div>

        <div className="grid two">
          <label className="field">
            <span>{t("downloadFolderLabel")}</span>
            <input
              value={draft.downloadDir}
              onChange={(event) => patch("downloadDir", event.currentTarget.value)}
              dir="ltr"
            />
            <small className="muted">{t("downloadFolderHint")}</small>
          </label>
          <label className="field">
            <span>{t("defaultPresetLabel")}</span>
            <select
              value={draft.preset}
              onChange={(event) =>
                patch("preset", event.currentTarget.value as Preset)
              }
            >
              {PRESETS.map((value) => (
                <option key={value} value={value}>
                  {presetLabel(t, value)}
                </option>
              ))}
            </select>
          </label>
        </div>

        <label className="field">
          <span>{t("templateLabel")}</span>
          <input
            value={draft.template}
            onChange={(event) => patch("template", event.currentTarget.value)}
            dir="ltr"
          />
          <small className="muted">{t("templateSettingsHint")}</small>
        </label>

        <div className="grid two">
          <label className="field">
            <span>{t("concurrentFragmentsLabel")}</span>
            <input
              type="number"
              min={1}
              max={32}
              value={draft.concurrentFragments}
              onChange={(event) =>
                patch("concurrentFragments", Number(event.currentTarget.value))
              }
            />
            <small className="muted">{t("concurrencySettingsHint")}</small>
          </label>
          <div className="field">
            <span>{t("languageTitle")}</span>
            <select
              value={draft.language}
              onChange={(event) =>
                patch("language", event.currentTarget.value as Language)
              }
            >
              <option value="en">{t("english")}</option>
              <option value="ar">{t("arabic")}</option>
            </select>
            <small className="muted">{t("languageHint")}</small>
          </div>
        </div>

        <h3>{t("sponsorblockLabel")}</h3>
        <div className="grid two">
          <div className="field">
            <label className="check">
              <input
                type="checkbox"
                checked={draft.sponsorblockEnabled}
                onChange={(event) =>
                  patch("sponsorblockEnabled", event.currentTarget.checked)
                }
              />
              {t("sponsorblockEnabledLabel")}
            </label>
          </div>
          <label className="field">
            <span>{t("sponsorblockModeLabel")}</span>
            <select
              value={draft.sponsorblockMode}
              onChange={(event) =>
                patch(
                  "sponsorblockMode",
                  event.currentTarget.value as SponsorBlockMode,
                )
              }
              disabled={!draft.sponsorblockEnabled}
            >
              <option value="mark">{t("sponsorblockMark")}</option>
              <option value="remove">{t("sponsorblockRemove")}</option>
            </select>
          </label>
        </div>
        <label className="field">
          <span>{t("sponsorblockCategoriesLabel")}</span>
          <input
            value={draft.sponsorblockCategories}
            onChange={(event) =>
              patch("sponsorblockCategories", event.currentTarget.value)
            }
            disabled={!draft.sponsorblockEnabled}
            dir="ltr"
          />
          <small className="muted">{t("sponsorblockCategoriesHint")}</small>
        </label>

        <h3>{t("networkTitle")}</h3>
        <p className="muted">{t("networkHint")}</p>
        <div className="grid two">
          <label className="field">
            <span>{t("proxyLabel")}</span>
            <input
              value={draft.proxy}
              onChange={(event) => patch("proxy", event.currentTarget.value)}
              placeholder="socks5://127.0.0.1:1080"
              dir="ltr"
            />
            <small className="muted">{t("proxyHint")}</small>
          </label>
          <label className="field">
            <span>{t("rateLimitLabel")}</span>
            <input
              value={draft.rateLimit}
              onChange={(event) => patch("rateLimit", event.currentTarget.value)}
              placeholder="2M"
              dir="ltr"
            />
            <small className="muted">{t("rateLimitHint")}</small>
          </label>
        </div>
      </section>

      <section className="panel">
        <div className="panel-heading">
          <div>
            <h2>{t("binariesTitle")}</h2>
            <p className="muted">{t("binariesHint")}</p>
          </div>
          <button
            type="button"
            className="button secondary"
            onClick={detect}
            disabled={detecting || !isTauri}
          >
            {detecting ? t("detecting") : t("detectBinaries")}
          </button>
        </div>

        <div className="tool-list">
          {binaries ? (
            <>
              <ToolRow t={t} tool={binaries.ytDlp} />
              <ToolRow t={t} tool={binaries.ffmpeg} />
              <ToolRow t={t} tool={binaries.deno} />
            </>
          ) : (
            <div className="empty">{detecting ? t("detecting") : t("none")}</div>
          )}
        </div>

        <div className="note">
          <strong>{t("managedCopyPath")}</strong>
          <span className="mono" dir="ltr">
            {binaries?.managedYtDlpPath || runtime?.managedYtDlpPath || "—"}
          </span>
          <small className="muted">{t("managedCopyHint")}</small>
          <small className="muted">{t("denoNote")}</small>
        </div>
      </section>

      <section className="panel">
        <div className="panel-heading">
          <div>
            <h2>{t("updatesTitle")}</h2>
            <p className="muted">{t("updatesHint")}</p>
          </div>
          <div className="row wrap">
            <button
              type="button"
              className="button secondary"
              onClick={checkForUpdates}
              disabled={checking || updating || !isTauri}
            >
              {checking ? t("checkingUpdates") : t("checkUpdates")}
            </button>
            <button
              type="button"
              className="button primary"
              onClick={installUpdate}
              disabled={checking || updating || !isTauri}
            >
              {updating ? t("updatingUpdate") : t("updateYtDlp")}
            </button>
          </div>
        </div>

        <div className="version-grid">
          <div>
            <span className="muted">{t("currentVersion")}</span>
            <strong className="ltr-nums">
              {check?.currentVersion || t("managedVersionUnknown")}
            </strong>
          </div>
          <div>
            <span className="muted">{t("latestVersion")}</span>
            <strong className="ltr-nums">
              {check?.latestVersion || t("unknown")}
            </strong>
          </div>
          <div>
            <span className="muted">{t("updateBackup")}</span>
            <strong className="ltr-nums">
              {updateResult?.backupPath || t("none")}
            </strong>
          </div>
        </div>

        {check && (
          <div className={check.updateAvailable ? "notice warn" : "notice ok"}>
            {check.updateAvailable ? t("updateAvailable") : t("upToDate")}
            {check.releaseUrl && (
              <span className="mono" dir="ltr">
                {check.releaseUrl}
              </span>
            )}
          </div>
        )}

        {updateResult && (
          <div className={updateResult.updated ? "notice ok" : "notice error"}>
            <strong>
              {updateResult.updated ? t("updateSucceeded", {
                path: updateResult.backupPath || t("none"),
              }) : t("updateFailed")}
            </strong>
            {updateResult.message && <small>{updateResult.message}</small>}
          </div>
        )}

        <small className="muted">{t("managedOnlyNote")}</small>
      </section>
    </div>
  );
}
