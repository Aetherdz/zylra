import {
  memo,
  useCallback,
  useEffect,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type FocusEvent,
} from "react";
import {
  defaultRangeExtractor,
  useVirtualizer,
  type Range,
} from "@tanstack/react-virtual";
import { api, isTauri, thumbnailSource } from "../api";
import { probeListSnapshot } from "../devProbe";
import { errorMessage } from "../errors";
import { formatDate, truncateMiddle } from "../format";
import type { TFunction } from "../i18n";
import type { HistoryItem, Language } from "../types";
import { ConfirmDialog } from "./Dialog";

type Notify = (kind: "info" | "error" | "success", text: string) => void;

const PLAYABLE_RE = /\.(mp4|m4v|webm|mov|mkv|avi|flv|ts|mp3|m4a|aac|ogg|opus|flac|wav)$/i;

const OVERSCAN = 6;

function historyMark(item: HistoryItem): string {
  const name = item.filePath || item.title || item.url;
  const match = /\.([a-z0-9]{2,5})(?:$|[?#])/i.exec(name.trim());
  return match ? match[1].slice(0, 4).toUpperCase() : "FILE";
}

const HistoryRow = memo(function HistoryRow({
  item,
  index,
  total,
  measureRef,
  translateY,
  t,
  language,
  onPlay,
  copy,
  run,
  onDelete,
}: {
  item: HistoryItem;
  index: number;
  total: number;
  measureRef: (node: HTMLLIElement | null) => void;
  translateY: number;
  t: TFunction;
  language: Language;
  onPlay: (id: number) => void;
  copy: (value: string) => void;
  run: (action: () => Promise<unknown>, successText: string) => void;
  onDelete: (item: HistoryItem) => void;
}) {
  return (
    <li
      ref={measureRef}
      className="history-card card"
      data-index={index}
      aria-posinset={index + 1}
      aria-setsize={total}
      style={{ transform: `translateY(${translateY}px)` }}
    >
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
          onClick={() => onDelete(item)}
        >
          {t("deleteEntry")}
        </button>
      </div>
    </li>
  );
});

export function HistoryView({
  t,
  language,
  items,
  loaded = true,
  onChanged,
  onPlay,
  notify,
}: {
  t: TFunction;
  language: Language;
  items: HistoryItem[];
  loaded?: boolean;
  onChanged: () => void;
  onPlay: (id: number) => void;
  notify: Notify;
}) {
  const [query, setQuery] = useState("");
  const [confirmClear, setConfirmClear] = useState(false);
  const [pendingDelete, setPendingDelete] = useState<HistoryItem | null>(null);
  const [focusedIndex, setFocusedIndex] = useState<number | null>(null);
  const [scroller, setScroller] = useState<HTMLElement | null>(null);
  const [scrollMargin, setScrollMargin] = useState(0);
  const listRef = useRef<HTMLUListElement | null>(null);
  const lastQueryRef = useRef(query);
  const focusedIndexRef = useRef<number | null>(null);
  focusedIndexRef.current = focusedIndex;

  useEffect(() => {
    probeListSnapshot("history", listRef.current, scroller);
  });
  useEffect(() => {
    if (!import.meta.env.DEV || !scroller) return;
    const onScroll = () =>
      probeListSnapshot("history", listRef.current, scroller);
    scroller.addEventListener("scroll", onScroll, { passive: true });
    return () => scroller.removeEventListener("scroll", onScroll);
  }, [scroller]);

  const trimmedQuery = query.trim().toLowerCase();
  const hasQuery = trimmedQuery.length > 0;
  // Build one lowercase haystack per row while a search is active, so typing
  // only scans strings instead of re-joining and lowercasing every row on each
  // keystroke.
  const searchIndex = useMemo(() => {
    if (!hasQuery) return null;
    return items.map(
      (item) =>
        [
          item,
          [item.title, item.url, item.extractor, item.filePath]
            .join(" ")
            .toLowerCase(),
        ] as const,
    );
  }, [items, hasQuery]);

  const filtered = useMemo(() => {
    if (!hasQuery || !searchIndex) return items;
    const matches: HistoryItem[] = [];
    for (const [item, haystack] of searchIndex) {
      if (haystack.includes(trimmedQuery)) matches.push(item);
    }
    return matches;
  }, [items, hasQuery, searchIndex, trimmedQuery]);

  const total = filtered.length;
  const totalRef = useRef(total);
  totalRef.current = total;

  const rangeExtractor = useCallback((range: Range) => {
    const indices = defaultRangeExtractor(range);
    const focused = focusedIndexRef.current;
    if (
      focused !== null &&
      focused >= 0 &&
      focused < totalRef.current &&
      !indices.includes(focused)
    ) {
      indices.push(focused);
    }
    return indices;
  }, []);

  const virtualizer = useVirtualizer({
    count: total,
    getScrollElement: () => scroller,
    estimateSize: () => 104,
    overscan: OVERSCAN,
    gap: 8,
    scrollMargin,
    rangeExtractor,
    getItemKey: (index) => filtered[index]?.id ?? index,
  });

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

  const measureScrollMargin = useCallback(() => {
    const list = listRef.current;
    if (!list || !scroller) return;
    const next = Math.max(
      0,
      list.getBoundingClientRect().top -
        scroller.getBoundingClientRect().top +
        scroller.scrollTop,
    );
    setScrollMargin((current) =>
      Math.abs(current - next) < 0.5 ? current : next,
    );
  }, [scroller]);

  // Runs after every commit so the toolbar height, item changes and window
  // resizes keep the list offset aligned with the scroll container.
  useLayoutEffect(() => {
    const list = listRef.current;
    if (!list) return;
    const found = list.closest<HTMLElement>(".app-main");
    if (found && found !== scroller) setScroller(found);
    measureScrollMargin();
  });

  useEffect(() => {
    if (!scroller) return;
    const measure = () => measureScrollMargin();
    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      observer = new ResizeObserver(measure);
      observer.observe(scroller);
    }
    window.addEventListener("resize", measure);
    return () => {
      observer?.disconnect();
      window.removeEventListener("resize", measure);
    };
  }, [scroller, measureScrollMargin]);

  useEffect(() => {
    if (lastQueryRef.current === query) return;
    lastQueryRef.current = query;
    setFocusedIndex(null);
    const target =
      scroller ?? listRef.current?.closest<HTMLElement>(".app-main") ?? null;
    if (target) target.scrollTop = 0;
  }, [query, scroller]);

  useEffect(() => {
    if (focusedIndex !== null && focusedIndex >= total) setFocusedIndex(null);
  }, [focusedIndex, total]);

  const handleFocus = useCallback((event: FocusEvent<HTMLUListElement>) => {
    const target = (event.target as HTMLElement).closest<HTMLElement>("li[data-index]");
    if (!target) return;
    const index = Number(target.dataset.index);
    if (!Number.isNaN(index)) setFocusedIndex(index);
  }, []);

  const handleBlur = useCallback((event: FocusEvent<HTMLUListElement>) => {
    const next = event.relatedTarget as Node | null;
    if (!next || !event.currentTarget.contains(next)) setFocusedIndex(null);
  }, []);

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

      {total === 0 ? (
        !loaded ? (
          <div className="loading">{t("loading")}</div>
        ) : (
          <div className="empty card">
            <p>{items.length === 0 ? t("historyEmpty") : t("historySearchEmpty")}</p>
          </div>
        )
      ) : (
        <ul
          className="history-list"
          ref={listRef}
          style={{ height: virtualizer.getTotalSize() }}
          onFocusCapture={handleFocus}
          onBlurCapture={handleBlur}
        >
          {virtualizer.getVirtualItems().map((virtualRow) => {
            const item = filtered[virtualRow.index];
            if (!item) return null;
            return (
              <HistoryRow
                key={item.id}
                item={item}
                index={virtualRow.index}
                total={total}
                measureRef={virtualizer.measureElement}
                translateY={virtualRow.start - scrollMargin}
                t={t}
                language={language}
                onPlay={onPlay}
                copy={copy}
                run={run}
                onDelete={setPendingDelete}
              />
            );
          })}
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
