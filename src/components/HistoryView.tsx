import { useCallback, useMemo, useState } from "react";
import { api, isTauri, thumbnailSource } from "../api";
import { errorMessage } from "../errors";
import { formatDate, truncateMiddle } from "../format";
import type { TFunction } from "../i18n";
import type { HistoryItem, Language } from "../types";
import { ConfirmDialog } from "./Dialog";

type Notify = (kind: "info" | "error" | "success", text: string) => void;

const PLAYABLE_RE = /\.(mp4|m4v|webm|mov|mkv|avi|flv|ts|mp3|m4a|aac|ogg|opus|flac|wav)$/i;

function historyMark(item: HistoryItem): string {
  const name = item.filePath || item.title || item.url;
  const match = /\.([a-z0-9]{2,5})(?:$|[?#])/i.exec(name.trim());
  return match ? match[1].slice(0, 4).toUpperCase() : "FILE";
}

export function HistoryView({
  t,
  language,
  items,
  onChanged,
  onPlay,
  notify,
}: {
  t: TFunction;
  language: Language;
  items: HistoryItem[];
  onChanged: () => void;
  onPlay: (id: number) => void;
  notify: Notify;
}) {
  const [query, setQuery] = useState("");
  const [confirmClear, setConfirmClear] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<HistoryItem | null>(null);

  const filtered = useMemo(() => {
    const needle = query.trim().toLowerCase();
    if (!needle) return items;
    return items.filter((item) =>
      [item.title, item.url, item.extractor, item.filePath]
        .join(" ")
        .toLowerCase()
        .includes(needle),
    );
  }, [items, query]);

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

  const clear = useCallback(async () => {
    if (!isTauri) return;
    try {
      const count = await api.clearHistory();
      notify("info", t("clearedCount", { count }));
      onChanged();
    } catch (error) {
      notify("error", errorMessage(t, error));
    }
  }, [notify, onChanged, t]);

  const run = useCallback(
    async (action: () => Promise<unknown>, successText: string) => {
      if (!isTauri) return;
      try {
        await action();
        notify("success", successText);
        onChanged();
      } catch (error) {
        notify("error", errorMessage(t, error));
      }
    },
    [notify, onChanged, t],
  );

  const removeEntry = useCallback(
    async (item: HistoryItem) => {
      setPendingDelete(null);
      await run(() => api.deleteHistoryEntry(item.id), t("saved"));
    },
    [run, t],
  );

  return (
    <div className="view history-view">
      <div className="history-toolbar card">
        <div className="search-field">
          <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.8" strokeLinecap="round" aria-hidden="true">
            <circle cx="11" cy="11" r="7" />
            <path d="m20 20-3.5-3.5" />
          </svg>
          <input
            className="text-input"
            value={query}
            placeholder={t("historySearchPlaceholder")}
            onChange={(event) => setQuery(event.target.value)}
            aria-label={t("searchHistory")}
          />
        </div>
        <button type="button" className="btn ghost small" onClick={() => setConfirmClear(true)} disabled={!items.length}>
          {t("clearHistory")}
        </button>
      </div>

      {filtered.length === 0 ? (
        <div className="empty card">
          <p>{items.length === 0 ? t("historyEmpty") : t("historySearchEmpty")}</p>
        </div>
      ) : (
        <ul className="history-list">
          {filtered.map((item) => (
            <li key={item.id} className="history-card card">
              <div className="history-thumb">
                {item.thumbnailUrl ? (
                  <img
                    src={thumbnailSource(item.thumbnailUrl)}
                    alt=""
                    loading="lazy"
                  />
                ) : (
                  <span className="history-thumb-fallback" aria-hidden="true">
                    {historyMark(item)}
                  </span>
                )}
              </div>
              <div className="history-main">
                <strong title={item.title || item.url}>{item.title || item.url}</strong>
                <span className="muted small">
                  {item.extractor || "—"} · {formatDate(item.completedAt, language)}
                </span>
                <code className="path-chip" title={item.filePath}>
                  {item.filePath ? truncateMiddle(item.filePath, 36, 18) : "—"}
                </code>
              </div>
              <div className="history-actions">
                {item.filePath && PLAYABLE_RE.test(item.filePath) && (
                  <button type="button" className="btn primary small" onClick={() => onPlay(item.id)}>
                    {t("playInApp")}
                  </button>
                )}
                {item.filePath && (
                  <button
                    type="button"
                    className="btn ghost small"
                    onClick={() => void run(() => api.openHistoryFile(item.id), t("saved"))}
                  >
                    {t("openFile")}
                  </button>
                )}
                {item.filePath && (
                  <button
                    type="button"
                    className="btn ghost small"
                    onClick={() => void run(() => api.revealHistoryItem(item.id), t("saved"))}
                  >
                    {t("revealFolder")}
                  </button>
                )}
                <button type="button" className="btn ghost small" onClick={() => void copy(item.url)}>
                  {t("copyUrl")}
                </button>
                {item.filePath && (
                  <button type="button" className="btn ghost small" onClick={() => void copy(item.filePath)}>
                    {t("filePath")}
                  </button>
                )}
                <button
                  type="button"
                  className="btn ghost small danger"
                  onClick={() => setPendingDelete(item)}
                >
                  {t("deleteEntry")}
                </button>
              </div>
            </li>
          ))}
        </ul>
      )}

      {pendingDelete && (
        <ConfirmDialog
          title={t("confirmTitle")}
          body={t("confirmDeleteEntryBody")}
          confirmLabel={t("confirmDelete")}
          cancelLabel={t("confirmKeep")}
          destructive
          onCancel={() => setPendingDelete(null)}
          onConfirm={() => void removeEntry(pendingDelete)}
        />
      )}

      {confirmClear && (
        <ConfirmDialog
          title={t("confirmTitle")}
          body={t("confirmClearHistoryBody")}
          confirmLabel={t("confirmDelete")}
          cancelLabel={t("confirmKeep")}
          destructive
          onCancel={() => setConfirmClear(false)}
          onConfirm={() => {
            setConfirmClear(false);
            void clear();
          }}
        />
      )}
    </div>
  );
}
