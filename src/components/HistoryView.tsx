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

export function HistoryView({ t, language, items, onChanged, notify }: Props) {
  async function clearHistory() {
    if (!window.confirm(t("confirmClearHistory"))) return;
    try {
      const count = await api.clearHistory();
      if (count > 0) notify("info", t("clearedCount", { count }));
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

      {items.length === 0 ? (
        <div className="empty">{t("historyEmpty")}</div>
      ) : (
        <ul className="history">
          {items.map((item) => (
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
