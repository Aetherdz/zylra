import { useCallback, useEffect, useState } from "react";
import { api, isTauri } from "../api";
import type { TFunction } from "../i18n";
import type { ExtensionStatus, InstallReport } from "../types";

type Notify = (kind: "info" | "error" | "success", text: string) => void;

const CAPABILITIES = [
  "extensionCap1",
  "extensionCap2",
  "extensionCap3",
  "extensionCap4",
  "extensionCap5",
] as const;

const BROWSERS = ["Chrome", "Edge", "Brave", "Opera", "Vivaldi", "Firefox"];

const EXTENSION_SETTINGS = [
  "extensionSettingQuality",
  "extensionSettingPlaylist",
  "extensionSettingLanguage",
  "extensionSettingNotifications",
] as const;

/**
 * Dedicated home for the browser extension: connection state, the one-time
 * bridge registration, diagnostics, and a short map of where the extension's own
 * preferences live. Kept out of Settings so that page stays about the app.
 */
export function ExtensionView({
  t,
  notify,
}: {
  t: TFunction;
  notify: Notify;
}) {
  const [status, setStatus] = useState<ExtensionStatus | null>(null);
  const [checking, setChecking] = useState(false);
  const [installing, setInstalling] = useState(false);
  const [report, setReport] = useState<InstallReport | null>(null);
  const [manualOpen, setManualOpen] = useState(false);
  const [manualPath, setManualPath] = useState("");

  const refresh = useCallback(async () => {
    if (!isTauri) return;
    setChecking(true);
    try {
      setStatus(await api.extensionStatus());
    } catch (error) {
      notify("error", String(error));
    } finally {
      setChecking(false);
    }
  }, [notify]);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") void refresh();
    }, 4000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const install = useCallback(
    async (path?: string) => {
      setInstalling(true);
      try {
        const result = await api.installExtensionHost(path);
        setReport(result);
        setManualOpen(false);
        setManualPath("");
        notify("success", t("extensionInstalledFor", { targets: result.targets.join(", ") }));
        await refresh();
      } catch (error) {
        notify("error", String(error));
      } finally {
        setInstalling(false);
      }
    },
    [notify, refresh, t],
  );

  const connected = status?.connected ?? false;
  const installed = status?.hostInstalled ?? false;
  const source = status?.hostSource ?? "";
  const busy = installing || checking;
  const clients = status?.clients ?? 0;

  return (
    <div className="view extension-view">
      <section className={`extension-hero${connected ? " online" : ""}`}>
        <div className="extension-hero-state">
          <span className={`status-dot${connected ? " online" : ""}`} aria-hidden="true" />
          <div>
            <h2>{connected ? t("extensionConnected") : t("extensionOffline")}</h2>
            <p className="muted small">
              {connected
                ? clients > 1
                  ? t("extensionClients", { count: clients })
                  : t("extensionHeroConnected")
                : t("extensionHeroOffline")}
            </p>
          </div>
        </div>
        <div className="extension-hero-actions">
          <button
            type="button"
            className="btn primary small"
            onClick={() => void install()}
            disabled={busy || !source}
          >
            {installing
              ? t("extensionInstalling")
              : installed
                ? t("extensionReinstall")
                : t("extensionInstall")}
          </button>
          <button
            type="button"
            className="btn ghost small"
            onClick={() => void refresh()}
            disabled={busy}
          >
            {checking && !installing ? t("loading") : t("refresh")}
          </button>
        </div>
      </section>

      <div className="extension-body">
        <section className="card settings-card extension-setup">
          <header>
            <h2>{t("extensionSetupTitle")}</h2>
            <span className={`muted small${installed ? " ok-text" : ""}`}>
              {installed
                ? t("extensionHostInstalled")
                : source
                  ? t("extensionHostReady")
                  : t("extensionHostMissing")}
            </span>
          </header>

          <div className="extension-setup-grid">
            <div className="extension-setup-main">
              <p className="field-hint">{t("extensionSetupLead")}</p>

              <div className="extension-rows">
                <span className="muted small">{t("extensionSource")}</span>
                <code className="mono small" dir="ltr">
                  {source || "—"}
                </code>
              </div>

              {!source && (
                <p className="field-hint warn-text">{t("extensionSourceMissing")}</p>
              )}

              {report && (
                <>
                  <div className="extension-rows">
                    <span className="muted small">{t("extensionTargets")}</span>
                    <span className="small" dir="ltr">
                      {report.targets.join(", ")}
                    </span>
                    <span className="muted small">{t("extensionVersion")}</span>
                    <code className="mono small" dir="ltr">
                      {report.hostVersion}
                    </code>
                  </div>
                  {report.warnings.length > 0 && (
                    <ul className="extension-warnings">
                      {report.warnings.map((warning) => (
                        <li key={warning} className="muted small" dir="auto">
                          {warning}
                        </li>
                      ))}
                    </ul>
                  )}
                </>
              )}
            </div>

            <div className="extension-setup-side">
              <span className="eyebrow">{t("extensionManualTitle")}</span>
              <p className="field-hint">{t("extensionManualHint")}</p>
              <button
                type="button"
                className="btn subtle small"
                onClick={() => setManualOpen((open) => !open)}
                disabled={installing}
              >
                {manualOpen ? t("extensionPickHide") : t("extensionPick")}
              </button>

              {manualOpen && (
                <div className="extension-manual">
                  <input
                    className="text-input mono"
                    type="text"
                    spellCheck={false}
                    dir="ltr"
                    placeholder={t("extensionPickPlaceholder")}
                    value={manualPath}
                    onChange={(event) => setManualPath(event.target.value)}
                    disabled={installing}
                  />
                  <button
                    type="button"
                    className="btn ghost small"
                    onClick={() => void install(manualPath.trim())}
                    disabled={installing || manualPath.trim().length === 0}
                  >
                    {t("extensionInstallFrom")}
                  </button>
                </div>
              )}

              {report && <p className="field-hint">{t("extensionRestart")}</p>}
            </div>
          </div>
        </section>

        <section className="card settings-card">
          <header>
            <h2>{t("extensionDiagnostics")}</h2>
          </header>
          <div className="extension-rows">
            <span className="muted small">{t("extensionSocket")}</span>
            <code className="mono small" dir="ltr">
              {status?.socket || "—"}
            </code>
            <span className="muted small">{t("extensionIdLabel")}</span>
            <code className="mono small" dir="ltr">
              {status?.extensionId || "—"}
            </code>
            <span className="muted small">{t("extensionFirefoxIdLabel")}</span>
            <code className="mono small" dir="ltr">
              {status?.geckoId || "—"}
            </code>
          </div>
          <p className="field-hint">{t("extensionPrivacy")}</p>
        </section>

        <section className="card settings-card">
          <header>
            <h2>{t("extensionCapabilities")}</h2>
          </header>
          <ul className="extension-capabilities">
            {CAPABILITIES.map((key) => (
              <li key={key}>
                <svg
                  viewBox="0 0 24 24"
                  width="15"
                  height="15"
                  fill="none"
                  stroke="currentColor"
                  strokeWidth="2.1"
                  strokeLinecap="round"
                  strokeLinejoin="round"
                  aria-hidden="true"
                >
                  <path d="M5 12.5 9.5 17 19 7" />
                </svg>
                <span>{t(key)}</span>
              </li>
            ))}
          </ul>
          <div className="extension-chips">
            {BROWSERS.map((browser) => (
              <span key={browser} className="chip" dir="ltr">
                {browser}
              </span>
            ))}
          </div>
        </section>

        <section className="card settings-card">
          <header>
            <h2>{t("extensionSettingsTitle")}</h2>
          </header>
          <p className="field-hint">{t("extensionSettingsLead")}</p>
          <ul className="extension-settings-list">
            {EXTENSION_SETTINGS.map((key) => (
              <li key={key} className="small">
                {t(key)}
              </li>
            ))}
          </ul>
          <p className="field-hint">{t("extensionSettingsHint")}</p>
        </section>
      </div>
    </div>
  );
}
