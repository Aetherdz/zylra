import { useEffect, useState } from "react";
import { api, isTauri } from "../api";
import { formatDate } from "../format";
import type { TFunction } from "../i18n";
import type { HistoryItem, Language } from "../types";

interface Props {
  t: TFunction;
  language: Language;
  items: HistoryItem[];
  onChanged: () => void;
  notify: (kind: "info" | "error" | "success", text: string) => void;
}

function matches(item: HistoryItem, needle: string): boolean {
  return [item.title, item.url, item.extractor, item.videoId, item.filePath]
    .join("\n")
    .toLowerCase()
    .includes(needle);
}

export function HistoryView({ t, language, items, onChanged, notify }: Props) {
  const [query, setQuery] = useState("");
  const [results, setResults] = useState<HistoryItem[] | null>(null);

  useEffect(() => {
    const needle = query.trim();
    if (!needle) {
      setResults(null);
      return;
    }
    if (!isTauri) {
      const lowered = needle.toLowerCase();
      setResults(items.filter((item) => matches(item, lowered)));
      return;
    }
    let cancelled = false;
    const timer = window.setTimeout(() => {
      api
        .searchHistory(needle)
        .then((found) => {
          if (!cancelled) setResults(found);
        })
        .catch(() => {
          if (!cancelled) setResults([]);
        });
    }, 200);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [query, items]);

  async function clearHistory() {
    if (!window.confirm(t("confirmClearHistory"))) return;
    try {
      const count = await api.clearHistory();
      if (count > 0) notify("info", t("clearedCount", { count }));
      setQuery("");
      setResults(null);
      onChanged();
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      notify(
        "error",
        message === "backend-unavailable"
          ? t("backendUnavailable")
          : `${t("actionFailed")}: ${message}`,
      );
    }
  }

  const shown = query.trim() && results ? results : items;
  const isSearching = query.trim().length > 0;

  return (
    <section className="panel">
      <div className="panel-heading">
        <div>
          <h2>{t("historyTitle")}</h2>
          <p className="muted">{t("openFolderUnavailable")}</p>
        </div>
        <button
          type="button"
          className="button secondary"
          onClick={clearHistory}
          disabled={!isTauri || items.length === 0}
        >
          {t("clearHistory")}
        </button>
      </div>

      <label className="field search-field">
        <span>{t("searchHistory")}</span>
        <input
          type="search"
          value={query}
          onChange={(event) => setQuery(event.currentTarget.value)}
          placeholder={t("historySearchPlaceholder")}
          spellCheck={false}
        />
      </label>

      {shown.length === 0 ? (
        <div className="empty">
          {isSearching ? t("historySearchEmpty") : t("historyEmpty")}
        </div>
      ) : (
        <ul className="history">
          {shown.map((item) => (
            <li key={item.id}>
              <div>
                <strong>{item.title || t("unknownTitle")}</strong>
                <span className="url" dir="ltr">
                  {item.url}
                </span>
                <div className="file-path">
                  <b>{t("filePath")}</b>
                  <span dir="ltr">{item.filePath || t("none")}</span>
                </div>
              </div>
              <div className="history-meta">
                <span>{t("downloadedAt")}</span>
                <strong>{formatDate(item.completedAt, language)}</strong>
                {item.extractor && (
                  <small dir="ltr">
                    {item.extractor}:{item.videoId}
                  </small>
                )}
              </div>
            </li>
          ))}
        </ul>
      )}
    </section>
  );
}
