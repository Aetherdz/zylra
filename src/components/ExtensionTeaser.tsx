import { useCallback, useEffect, useState } from "react";
import { api, isTauri } from "../api";
import type { TFunction } from "../i18n";
import type { ExtensionStatus } from "../types";

/**
 * Slim pointer inside Settings. The operational surface lives on its own tab;
 * this row only answers "is a browser attached right now?" and gets out of the
 * way.
 */
export function ExtensionTeaser({
  t,
  onOpen,
}: {
  t: TFunction;
  onOpen: () => void;
}) {
  const [status, setStatus] = useState<ExtensionStatus | null>(null);

  const refresh = useCallback(async () => {
    if (!isTauri) return;
    try {
      setStatus(await api.extensionStatus());
    } catch {
      // Settings must stay usable even if the bridge is unavailable.
    }
  }, []);

  useEffect(() => {
    void refresh();
    const timer = window.setInterval(() => {
      if (document.visibilityState === "visible") void refresh();
    }, 5000);
    return () => window.clearInterval(timer);
  }, [refresh]);

  const connected = status?.connected ?? false;
  const installed = status?.hostInstalled ?? false;

  return (
    <section className="card extension-teaser">
      <div className="extension-teaser-state">
        <span className={`status-dot${connected ? " online" : ""}`} aria-hidden="true" />
        <div>
          <h2>{t("extensionTitle")}</h2>
          <p className="muted small">
            {connected
              ? t("extensionConnected")
              : installed
                ? t("extensionHostInstalled")
                : t("extensionOffline")}
          </p>
        </div>
      </div>
      <button type="button" className="btn ghost small" onClick={onOpen}>
        {t("extensionManage")}
      </button>
    </section>
  );
}
