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
import { api, isTauri, thumbnailSource } from "../api";
import { errorMessage } from "../errors";
import { formatDate, truncateMiddle } from "../format";
import type { TFunction } from "../i18n";
import type { HistoryItem, Language } from "../types";
import { ConfirmDialog } from "./Dialog";

type Notify = (kind: "info" | "error" | "success", text: string) => void;

const PLAYABLE_RE = /\.(mp4|m4v|webm|mov|mkv|avi|flv|ts|mp3|m4a|aac|ogg|opus|flac|wav)$/i;

const OVERSCAN = 6;
const INITIAL_ROWS = 16;
const ESTIMATED_PITCH = 100;

let cachedPitch = 0;

interface HistoryLayout {
  listTop: number;
  viewportH: number;
  scrollTop: number;
  pitch: number;
  cover: number;
}

function sameLayout(current: HistoryLayout | null, next: HistoryLayout): boolean {
  if (!current) return false;
  return (
    Math.abs(current.listTop - next.listTop) < 0.5 &&
    Math.abs(current.viewportH - next.viewportH) < 0.5 &&
    Math.abs(current.scrollTop - next.scrollTop) < 0.5 &&
    Math.abs(current.pitch - next.pitch) < 0.5 &&
    Math.abs(current.cover - next.cover) < 0.5
  );
}

function historyMark(item: HistoryItem): string {
  const name = item.filePath || item.title || item.url;
  const match = /\.([a-z0-9]{2,5})(?:$|[?#])/i.exec(name.trim());
  return match ? match[1].slice(0, 4).toUpperCase() : "FILE";
}

const HistoryRow = memo(function HistoryRow({
  item,
  index,
  total,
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
  t: TFunction;
  language: Language;
  onPlay: (id: number) => void;
  copy: (value: string) => void;
  run: (action: () => Promise<unknown>, successText: string) => void;
  onDelete: (item: HistoryItem) => void;
}) {
  return (
    <li
      className="history-card card"
      data-index={index}
      aria-posinset={index + 1}
      aria-setsize={total}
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
  const [layout, setLayout] = useState<HistoryLayout | null>(null);
  const [focusedIndex, setFocusedIndex] = useState<number | null>(null);
  const listRef = useRef<HTMLUListElement | null>(null);
  const scrollerRef = useRef<HTMLElement | null>(null);
  const layoutRef = useRef<HistoryLayout | null>(null);
  // Position inside the list (in rows) at the top of the visible area while a
  // width-band change is waiting for its new pitch to be committed.
  const anchorRef = useRef<{ position: number; pitch: number } | null>(null);
  const lastQueryRef = useRef(query);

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

  // One measurement drives every row: CSS pins the card height per width band,
  // so the pitch (card + row gap) is identical for all rows and total list
  // height stays exact when only the visible window is rendered.
  const syncLayout = useCallback(() => {
    const list = listRef.current;
    if (!list) return;
    const scroller =
      scrollerRef.current ?? list.closest<HTMLElement>(".app-main");
    if (!scroller) return;
    scrollerRef.current = scroller;

    const card = list.querySelector<HTMLElement>(".history-card");
    let measured = 0;
    if (card) {
      const gap = parseFloat(getComputedStyle(card).marginBottom) || 0;
      measured = card.getBoundingClientRect().height + gap;
    }
    if (measured > 0) cachedPitch = measured;

    const listRect = list.getBoundingClientRect();
    const scrollerRect = scroller.getBoundingClientRect();
    const topbar = scroller.querySelector<HTMLElement>(".topbar");
    // The sticky topbar overlays the top of the scroll viewport, so the first
    // visible row sits below it rather than at the raw scroll top.
    const cover = topbar
      ? Math.max(0, topbar.getBoundingClientRect().bottom - scrollerRect.top)
      : 0;
    const previous = layoutRef.current;
    const pitch = measured || cachedPitch || ESTIMATED_PITCH;
    const next: HistoryLayout = {
      listTop: listRect.top - scrollerRect.top + scroller.scrollTop,
      viewportH: scroller.clientHeight,
      scrollTop: scroller.scrollTop,
      pitch,
      cover,
    };
    // Crossing a width band changes the card height. Remember where the list
    // was at the top of the visible area; the layout effect restores it once
    // the spacers have been re-rendered with the new pitch. Writing scrollTop
    // here would be clamped by the browser to the old, shorter list height.
    if (
      previous &&
      previous.pitch > 0 &&
      Math.abs(previous.pitch - pitch) >= 0.5 &&
      previous.scrollTop + previous.cover > previous.listTop + 0.5
    ) {
      anchorRef.current = {
        position:
          anchorRef.current?.position ??
          (previous.scrollTop + previous.cover - previous.listTop) /
            previous.pitch,
        pitch,
      };
    }
    layoutRef.current = next;
    setLayout((current) => (sameLayout(current, next) ? current : next));
  }, []);

  // Re-measure after every commit (before paint) so clamping, item changes and
  // remounts are reflected on the next frame without waiting for an event.
  useLayoutEffect(() => {
    syncLayout();
    const anchor = anchorRef.current;
    if (anchor === null || !layout || Math.abs(layout.pitch - anchor.pitch) >= 0.5) {
      return;
    }
    const scroller =
      scrollerRef.current ?? listRef.current?.closest<HTMLElement>(".app-main") ?? null;
    const current = layoutRef.current;
    if (!scroller || !current) return;
    // The committed DOM now uses the new pitch, so the target row is within
    // the list's scroll height and the browser cannot clamp it.
    anchorRef.current = null;
    scroller.scrollTop = Math.max(
      0,
      current.listTop + anchor.position * current.pitch - current.cover,
    );
    syncLayout();
  });

  const total = filtered.length;
  const hasItems = total > 0;

  useEffect(() => {
    if (!hasItems) return;
    const list = listRef.current;
    if (!list) return;
    const scroller = list.closest<HTMLElement>(".app-main");
    if (!scroller) return;
    scrollerRef.current = scroller;

    let frame: number | null = null;
    const schedule = () => {
      if (frame !== null) return;
      frame = window.requestAnimationFrame(() => {
        frame = null;
        syncLayout();
      });
    };

    scroller.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    let observer: ResizeObserver | null = null;
    if (typeof ResizeObserver !== "undefined") {
      observer = new ResizeObserver(schedule);
      observer.observe(scroller);
      observer.observe(list);
    }
    return () => {
      scroller.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
      observer?.disconnect();
      if (frame !== null) window.cancelAnimationFrame(frame);
    };
  }, [hasItems, syncLayout]);

  useEffect(() => {
    if (lastQueryRef.current === query) return;
    lastQueryRef.current = query;
    setFocusedIndex(null);
    const scroller =
      scrollerRef.current ?? listRef.current?.closest<HTMLElement>(".app-main") ?? null;
    if (scroller) scroller.scrollTop = 0;
  }, [query]);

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

  const pitch = layout?.pitch ?? (cachedPitch || ESTIMATED_PITCH);
  let start = 0;
  let end = Math.min(total, INITIAL_ROWS);
  if (layout) {
    const viewTop = Math.max(0, layout.scrollTop - layout.listTop);
    const viewBottom = Math.max(
      0,
      layout.scrollTop + layout.viewportH - layout.listTop,
    );
    start = Math.max(0, Math.floor(viewTop / pitch) - OVERSCAN);
    end = Math.min(total, Math.ceil(viewBottom / pitch) + OVERSCAN);
  }
  if (total > 0) {
    start = Math.min(start, total - 1);
    end = Math.max(end, Math.min(total, start + 1));
    // Keep the focused row mounted while it is near the visible window.
    // Pinning a far-away focused row would span every row in between and
    // defeat the windowing, so scrolling away lets it unmount.
    if (
      focusedIndex !== null &&
      focusedIndex < total &&
      focusedIndex >= start - OVERSCAN &&
      focusedIndex <= end + OVERSCAN
    ) {
      start = Math.min(start, focusedIndex);
      end = Math.max(end, focusedIndex + 1);
    }
  }
  const focusedMounted =
    focusedIndex !== null && total > 0 && focusedIndex >= start && focusedIndex < end;
  useEffect(() => {
    if (focusedIndex !== null && !focusedMounted) setFocusedIndex(null);
  }, [focusedIndex, focusedMounted]);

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
          onFocusCapture={handleFocus}
          onBlurCapture={handleBlur}
        >
          {start > 0 && (
            <li
              className="history-spacer"
              aria-hidden="true"
              style={{ height: start * pitch }}
            />
          )}
          {filtered.slice(start, end).map((item, offset) => (
            <HistoryRow
              key={item.id}
              item={item}
              index={start + offset}
              total={total}
              t={t}
              language={language}
              onPlay={onPlay}
              copy={copy}
              run={run}
              onDelete={setPendingDelete}
            />
          ))}
          {end < total && (
            <li
              className="history-spacer"
              aria-hidden="true"
              style={{ height: (total - end) * pitch }}
            />
          )}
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
