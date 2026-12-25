import { useCallback, useEffect, useState } from "react";
import { api, isTauri } from "../api";
import { errorMessage } from "../errors";
import type { TFunction } from "../i18n";
import { useVisibleInterval } from "../useVisibleInterval";
import type {
  BrowserSetupReport,
  ExtensionStatus,
  InstallReport,
} from "../types";

type Notify = (kind: "info" | "error" | "success", text: string) => void;

const BROWSERS = ["Chrome", "Edge", "Brave", "Opera", "Vivaldi", "Firefox"];

/** Numeric version compare; anything unparsable counts as not older. */
function versionOlder(installed: string, latest: string): boolean {
  if (!installed || !latest) return false;
  // Chrome profile folders append `_0` to the version (`1.0.5_0`); it is the
  // same version, not a lower one.
  const parse = (value: string) =>
    value.replace(/_\d+$/, "").split(/[.-]/).map((part) => Number.parseInt(part, 10));
  const left = parse(installed);
  const right = parse(latest);
  const length = Math.max(left.length, right.length);
  for (let index = 0; index < length; index += 1) {
    const a = Number.isFinite(left[index]) ? left[index] : 0;
    const b = Number.isFinite(right[index]) ? right[index] : 0;
    if (a !== b) return a < b;
  }
  return false;
}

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
  const [setup, setSetup] = useState<BrowserSetupReport | null>(null);
  const [adding, setAdding] = useState(false);
  const [browserChoice, setBrowserChoice] = useState("");
  const [forcePolicy, setForcePolicy] = useState(false);
  const [removingPolicy, setRemovingPolicy] = useState(false);

  // Background polls pass force=false and spawn no process (D12); only the
  // manual "Check again" button rescans the process list and shows Loading.
  const refresh = useCallback(
    async (force = false) => {
      if (!isTauri) return;
      if (force) setChecking(true);
      try {
        setStatus(await api.extensionStatus(force));
      } catch (error) {
        notify("error", errorMessage(t, error));
      } finally {
        if (force) setChecking(false);
      }
    },
    [notify],
  );

  useEffect(() => {
    void refresh(false);
  }, [refresh]);
  useVisibleInterval(() => void refresh(false), 10000);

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
        notify("error", errorMessage(t, error));
      } finally {
        setInstalling(false);
      }
    },
    [notify, refresh, t],
  );

  const addToBrowser = useCallback(async () => {
    setAdding(true);
    try {
      const result = await api.installBrowserExtension(browserChoice || undefined, forcePolicy);
      setSetup(result);
      const written = result.policy.browsers.filter(
        (entry) => entry.status === "installed",
      );
      const updated = result.policy.updated ?? [];
      const verified = result.policy.browsers.find((entry) => entry.version);
      if (updated.length > 0) {
        notify(
          "success",
          t("extensionUpdated", {
            removed: updated.flatMap((entry) => entry.removed).join(", "),
            browsers: updated.map((entry) => entry.label).join(", "),
            version: updated[0].to,
          }),
        );
      } else if (verified?.version) {
        notify(
          "success",
          t("extensionBrowserReady", {
            browser: verified.label,
            version: verified.version,
          }),
        );
      } else if (result.policy.unpackedPath && !forcePolicy) {
        notify("info", t("extensionUnpackedTitle"));
      } else if (written.length > 0) {
        notify("info", t("extensionBrowserNotYet"));
      } else if (result.policy.unpackedPath) {
        notify("info", t("extensionUnpackedTitle"));
      } else if (result.policy.browsers.length === 0) {
        notify("error", t("extensionBrowserNone"));
      }
      await refresh();
    } catch (error) {
      notify("error", errorMessage(t, error));
    } finally {
      setAdding(false);
    }
  }, [browserChoice, forcePolicy, notify, refresh, t]);

  const removePolicy = useCallback(async () => {
    setRemovingPolicy(true);
    try {
      const result = await api.uninstallBrowserExtension();
      if (result.removed) {
        notify("success", result.detail || t("extensionPolicyRemoved"));
      } else {
        const detail = [result.detail, ...result.warnings].filter(Boolean).join(" ");
        notify("error", detail || t("actionFailed"));
      }
      await refresh();
    } catch (error) {
      notify("error", errorMessage(t, error));
    } finally {
      setRemovingPolicy(false);
    }
  }, [notify, refresh, t]);

  const connected = status?.connected ?? false;
  const installed = status?.hostInstalled ?? false;
  const source = status?.hostSource ?? "";
  // The three operations own separate flags (Imp 8): a manual refresh must not
  // disable "Add to browser", and installing must not hide the refresh action.
  const launch = useCallback(
    async (launcher: string, label: string) => {
      try {
        await api.launchBrowser(launcher);
        notify("success", t("extensionBrowserLaunched", { browser: label }));
      } catch (error) {
        notify("error", errorMessage(t, error));
      }
    },
    [notify, t],
  );
  const openExtensionPage = useCallback(
    async (launcher: string) => {
      try {
        await api.openExtensionPage(launcher);
      } catch (error) {
        notify("error", errorMessage(t, error));
      }
    },
    [notify, t],
  );
  const revealFolder = useCallback(
    async (path: string) => {
      try {
        await api.revealPath(path);
      } catch (error) {
        notify("error", errorMessage(t, error));
      }
    },
    [notify, t],
  );
  const copyPath = useCallback(
    async (path: string) => {
      try {
        await navigator.clipboard.writeText(path);
        notify("info", t("copied"));
      } catch {
        notify("error", t("actionFailed"));
      }
    },
    [notify, t],
  );
  const unpackedPath = setup?.policy.unpackedPath ?? "";
  const unpackedBrowser = setup?.policy.browsers[0] ?? null;
  const clients = status?.clients ?? 0;
  const availableBrowsers = status?.availableBrowsers ?? [];
  const defaultBrowser = status?.defaultBrowser ?? availableBrowsers[0] ?? "";
  const activeBrowserChoice = availableBrowsers.includes(browserChoice)
    ? browserChoice
    : "";
  const installedList = status?.installed ?? [];
  const installedDetail = installedList
    .map((entry) => `${entry.label} ${entry.version}`)
    .join(" · ");
  const latestVersion = status?.latestExtensionVersion ?? "";
  const outdated = installedList.filter((entry) =>
    versionOlder(entry.version, latestVersion),
  );
  const outdatedDetail = outdated
    .map((entry) => `${entry.label} ${entry.version}`)
    .join(" · ");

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
            {installedDetail && (
              <p className="muted small" dir="auto">
                {t("extensionInstalledIn", { detail: installedDetail })}
              </p>
            )}
            {outdated.length > 0 && (
              <p className="field-hint" dir="auto">
                {t("extensionOutdated", {
                  detail: outdatedDetail,
                  version: latestVersion,
                })}{" "}
                {t("extensionUpdateHint", { version: latestVersion })}
              </p>
            )}
          </div>
        </div>
        <div className="extension-hero-actions">
          {availableBrowsers.length > 1 && (
            <select
              className="text-input extension-browser-select"
              aria-label={t("extensionBrowserPick")}
              value={activeBrowserChoice}
              onChange={(event) => setBrowserChoice(event.target.value)}
              disabled={adding || installing}
            >
              <option value="">
                {defaultBrowser
                  ? t("extensionBrowserAuto", { browser: defaultBrowser })
                  : t("extensionBrowserAutoNone")}
              </option>
              {availableBrowsers.map((browser) => (
                <option key={browser} value={browser}>
                  {browser}
                </option>
              ))}
            </select>
          )}
          <div className="extension-hero-buttons">
            <button
              type="button"
              className="btn primary small"
              onClick={() => void addToBrowser()}
              disabled={adding || installing || removingPolicy}
            >
              {adding
                ? t("extensionAdding")
                : outdated.length > 0
                  ? t("extensionUpdateBrowser")
                  : t("extensionAddToBrowser")}
            </button>
            <button
              type="button"
              className="btn ghost small"
              onClick={() => void refresh(true)}
              disabled={checking}
            >
              {checking ? t("loading") : t("refresh")}
            </button>
          </div>
          <label className="extension-force-policy small">
            <input
              type="checkbox"
              checked={forcePolicy}
              onChange={(event) => setForcePolicy(event.target.checked)}
              disabled={adding || installing || removingPolicy}
            />
            <span>
              <span className="extension-force-policy-label">{t("extensionForcePolicyLabel")}</span>
              <span className="field-hint">{t("extensionForcePolicyHint")}</span>
            </span>
          </label>
          <div className="extension-hero-buttons">
            <button
              type="button"
              className="btn subtle small"
              onClick={() => void removePolicy()}
              disabled={adding || installing || removingPolicy}
            >
              {removingPolicy ? t("extensionRemovingPolicy") : t("extensionRemovePolicy")}
            </button>
          </div>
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
              <button
                type="button"
                className="btn subtle small"
                onClick={() => void install()}
                disabled={installing || adding || !source}
              >
                {installing ? t("extensionInstalling") : t("extensionBridgeOnly")}
              </button>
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
            <h2>{t("extensionBrowserResults")}</h2>
            {setup?.policy.elevated && (
              <span className="muted small">{t("extensionBrowserElevated")}</span>
            )}
          </header>

          {!setup && (
            <>
              <p className="field-hint">{t("extensionBrowserHint")}</p>
              <p className="field-hint">{t("extensionBrowserFirefox")}</p>
              <p className="field-hint">{t("extensionBrowserOpera")}</p>
            </>
          )}

          {setup && (
            <>
              {setup.policy.updated && setup.policy.updated.length > 0 && (
                <ul className="extension-warnings">
                  {setup.policy.updated.map((entry) => (
                    <li key={entry.label} className="ok-text small" dir="auto">
                      {entry.label} —{" "}
                      {t("extensionBrowserReplaced", {
                        removed: entry.removed.join(", "),
                        version: entry.to,
                      })}
                    </li>
                  ))}
                </ul>
              )}
              {setup.policy.browsers.length === 0 ? (
                <p className="field-hint warn-text">{t("extensionBrowserNone")}</p>
              ) : (
                <ul className="browser-results">
                  {setup.policy.browsers.map((entry) => (
                    <li key={entry.policyPath + entry.label}>
                      <div className="browser-result-main">
                        <span className="browser-name" dir="ltr">
                          {entry.label}
                        </span>
                      </div>
                      <div className="browser-result-side">
                        <span
                          className={
                            entry.version
                              ? "ok-text small"
                              : entry.status === "installed"
                                ? "small"
                                : entry.status === "pending"
                                  ? "small"
                                  : "warn-text small"
                          }
                        >
                          {entry.version
                            ? t("extensionBrowserVerified", {
                                version: entry.version,
                              })
                            : entry.status === "installed"
                              ? t("extensionBrowserWaiting")
                              : entry.status === "pending"
                                ? t("extensionBrowserPending")
                                : t("extensionBrowserFailed")}
                        </span>
                        {entry.launcher && (
                          <button
                            type="button"
                            className="btn ghost small"
                            onClick={() => void launch(entry.launcher!, entry.label)}
                          >
                            {t("extensionBrowserOpen", { browser: entry.label })}
                          </button>
                        )}
                      </div>
                      <code className="mono small" dir="ltr">
                        {entry.policyPath}
                      </code>
                      {entry.detail && (
                        <p className="field-hint" dir="auto">
                          {entry.detail}
                        </p>
                      )}
                    </li>
                  ))}
                </ul>
              )}

              {unpackedPath && (
                <div className="extension-unpacked">
                  <h3>{t("extensionUnpackedTitle")}</h3>
                  <p className="field-hint" dir="auto">
                    {t("extensionUnpackedHint")}
                  </p>
                  <ol className="extension-unpacked-steps">
                    <li>
                      <span>{t("extensionUnpackedStepOpen")}</span>
                      {unpackedBrowser?.launcher && (
                        <button
                          type="button"
                          className="btn ghost small"
                          onClick={() =>
                            void openExtensionPage(unpackedBrowser.launcher!)
                          }
                        >
                          {t("extensionUnpackedOpenPage")}
                        </button>
                      )}
                    </li>
                    <li>
                      <span>{t("extensionUnpackedStepLoad")}</span>
                      <div className="extension-unpacked-actions">
                        <code className="mono small" dir="ltr">
                          {unpackedPath}
                        </code>
                        <button
                          type="button"
                          className="btn ghost small"
                          onClick={() => void copyPath(unpackedPath)}
                        >
                          {t("extensionUnpackedCopy")}
                        </button>
                        <button
                          type="button"
                          className="btn ghost small"
                          onClick={() => void revealFolder(unpackedPath)}
                        >
                          {t("extensionUnpackedReveal")}
                        </button>
                      </div>
                    </li>
                  </ol>
                </div>
              )}

              {setup.hostError && (
                <p className="field-hint warn-text" dir="auto">
                  {setup.hostError}
                </p>
              )}
              {setup.policy.warnings.map((warning) => (
                <p key={warning} className="field-hint warn-text" dir="auto">
                  {warning}
                </p>
              ))}
              <p className="field-hint">{t("extensionBrowserFirefox")}</p>
              <p className="field-hint">{t("extensionBrowserOpera")}</p>
            </>
          )}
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
            <span className="muted small">{t("extensionEdgeIdLabel")}</span>
            <code className="mono small" dir="ltr">
              {status?.edgeExtensionId || "—"}
            </code>
            <span className="muted small">{t("extensionFirefoxIdLabel")}</span>
            <code className="mono small" dir="ltr">
              {status?.geckoId || "—"}
            </code>
          </div>
          <div className="extension-chips">
            {BROWSERS.map((browser) => (
              <span key={browser} className="chip" dir="ltr">
                {browser}
              </span>
            ))}
          </div>
          <p className="field-hint">{t("extensionPrivacy")}</p>
        </section>
      </div>
    </div>
  );
}
