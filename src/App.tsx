import { useCallback, useEffect, useMemo, useState } from "react";
import { api, isTauri, listenQueueChanged } from "./api";
import { DownloadsView } from "./components/DownloadsView";
import { HistoryView } from "./components/HistoryView";
import { SettingsView } from "./components/SettingsView";
import { directionFor, makeT } from "./i18n";
import type {
  DownloadItem,
  HistoryItem,
  Language,
  Settings,
} from "./types";

type Tab = "downloads" | "history" | "settings";

interface Banner {
  kind: "info" | "error" | "success";
  text: string;
}

const DEFAULT_SETTINGS: Settings = {
  downloadDir: "",
  language: "en",
  preset: "best",
  template: "%(title)s [%(id)s].%(ext)s",
  concurrentFragments: 4,
  sponsorblockEnabled: false,
  sponsorblockMode: "mark",
  sponsorblockCategories: "sponsor,selfpromo,interaction",
  proxy: "",
  rateLimit: "",
};

const storedLanguage: Language =
  typeof window !== "undefined" &&
  window.localStorage.getItem("zylra-language") === "ar"
    ? "ar"
    : "en";

export default function App() {
  const [tab, setTab] = useState<Tab>("downloads");
  const [language, setLanguage] = useState<Language>(storedLanguage);
  const [settings, setSettings] = useState<Settings>(DEFAULT_SETTINGS);
  const [queue, setQueue] = useState<DownloadItem[]>([]);
  const [history, setHistory] = useState<HistoryItem[]>([]);
  const [banner, setBanner] = useState<Banner | null>(null);
  const [ready, setReady] = useState(false);

  const t = useMemo(() => makeT(language), [language]);
  const notify = useCallback(
    (kind: Banner["kind"], text: string) => setBanner({ kind, text }),
    [],
  );

  const refreshQueue = useCallback(async () => {
    if (!isTauri) return;
    try {
      setQueue(await api.listQueue());
    } catch (error) {
      console.error(error);
    }
  }, []);

  const refreshHistory = useCallback(async () => {
    if (!isTauri) return;
    try {
      setHistory(await api.listHistory());
    } catch (error) {
      console.error(error);
    }
  }, []);

  const refreshAll = useCallback(async () => {
    await Promise.all([refreshQueue(), refreshHistory()]);
  }, [refreshQueue, refreshHistory]);

  useEffect(() => {
    let cancelled = false;
    async function bootstrap() {
      if (!isTauri) {
        setBanner({ kind: "error", text: makeT("en")("backendUnavailable") });
        setReady(true);
        return;
      }
      try {
        const loaded = await api.getSettings();
        if (cancelled) return;
        setSettings(loaded);
        setLanguage(loaded.language);
        await refreshAll();
      } catch (error) {
        if (!cancelled) {
          const message = error instanceof Error ? error.message : String(error);
          setBanner({
            kind: "error",
            text: `${makeT("en")("actionFailed")}: ${message}`,
          });
        }
      } finally {
        if (!cancelled) setReady(true);
      }
    }
    void bootstrap();
    return () => {
      cancelled = true;
    };
  }, [refreshAll]);

  useEffect(() => {
    if (!isTauri) return;
    let unlisten: (() => void) | undefined;
    let disposed = false;
    void listenQueueChanged(() => {
      void refreshAll();
    }).then((fn) => {
      if (disposed) fn();
      else unlisten = fn;
    });
    return () => {
      disposed = true;
      unlisten?.();
    };
  }, [refreshAll]);

  useEffect(() => {
    document.documentElement.lang = language;
    document.documentElement.dir = directionFor(language);
    window.localStorage.setItem("zylra-language", language);
  }, [language]);

  useEffect(() => {
    if (tab === "history") void refreshHistory();
  }, [tab, refreshHistory]);

  useEffect(() => {
    if (!banner) return;
    const timer = window.setTimeout(() => setBanner(null), 7000);
    return () => window.clearTimeout(timer);
  }, [banner]);

  useEffect(() => {
    if (settings.language !== language) {
      setLanguage(settings.language);
    }
  }, [settings.language, language]);

  const saveSettings = useCallback(
    async (next: Settings) => {
      setSettings(next);
      setLanguage(next.language);
      if (!isTauri) return;
      try {
        const saved = await api.saveSettings(next);
        setSettings(saved);
        setLanguage(saved.language);
      } catch (error) {
        const message = error instanceof Error ? error.message : String(error);
        notify("error", `${makeT(next.language)("actionFailed")}: ${message}`);
      }
    },
    [notify],
  );

  const changeLanguage = useCallback(
    (next: Language) => {
      setLanguage(next);
      void saveSettings({ ...settings, language: next });
    },
    [saveSettings, settings],
  );

  const navItems: { key: Tab; label: string }[] = [
    { key: "downloads", label: t("navDownloads") },
    { key: "history", label: t("navHistory") },
    { key: "settings", label: t("navSettings") },
  ];

  return (
    <div className="app-shell">
      <header className="app-header">
        <div className="brand">
          <div className="brand-mark" aria-hidden="true">
            Z
          </div>
          <div>
            <h1>{t("appName")}</h1>
            <p>{t("tagline")}</p>
          </div>
        </div>

        <nav className="tabs" aria-label={t("appName")}>
          {navItems.map((item) => (
            <button
              key={item.key}
              type="button"
              className={tab === item.key ? "tab active" : "tab"}
              onClick={() => setTab(item.key)}
            >
              {item.label}
            </button>
          ))}
        </nav>

        <div className="language-toggle" role="group" aria-label={t("languageLabel")}>
          <button
            type="button"
            className={language === "en" ? "active" : ""}
            onClick={() => changeLanguage("en")}
          >
            EN
          </button>
          <button
            type="button"
            className={language === "ar" ? "active" : ""}
            onClick={() => changeLanguage("ar")}
          >
            ع
          </button>
        </div>
      </header>

      {banner && (
        <div className={`banner ${banner.kind}`} role="status">
          <span>{banner.text}</span>
          <button
            type="button"
            className="banner-close"
            onClick={() => setBanner(null)}
            aria-label={t("close")}
          >
            ×
          </button>
        </div>
      )}

      <main className="app-main">
        {!ready ? (
          <div className="loading">{t("loading")}</div>
        ) : tab === "downloads" ? (
          <DownloadsView
            t={t}
            settings={settings}
            items={queue}
            onChanged={() => void refreshAll()}
            notify={notify}
          />
        ) : tab === "history" ? (
          <HistoryView
            t={t}
            language={language}
            items={history}
            onChanged={() => void refreshAll()}
            notify={notify}
          />
        ) : (
          <SettingsView
            t={t}
            settings={settings}
            onSaved={(next) => {
              setSettings(next);
              setLanguage(next.language);
              void refreshAll();
            }}
            notify={notify}
          />
        )}
      </main>
    </div>
  );
}
