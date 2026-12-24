import { describe, expect, it } from "vitest";
import { mergeQueue, sameItem, totalSeries } from "./App";
import { thumbnailSource } from "./api";
import {
  categoryClass,
  filterQueue,
  hostMatches,
  hostOf,
  jobForItem,
  parseProfiles,
  singleHttpUrl,
  thumbLabel,
  urlHost,
  visiblePendingRows,
  type QueueFilter,
} from "./components/DownloadsView";
import { historyMark } from "./components/HistoryView";
import {
  archiveJob,
  historyItem,
  queueItem,
  queueItemWithStatus,
} from "./test/fixtures";

describe("queue list filtering", () => {
  const queued = queueItemWithStatus(1, "queued");
  const expanding = queueItemWithStatus(2, "expanding");
  const downloading = queueItemWithStatus(3, "downloading");
  const paused = queueItemWithStatus(4, "paused");
  const completed = queueItemWithStatus(5, "completed");
  const error = queueItemWithStatus(6, "error");
  const canceled = queueItemWithStatus(7, "canceled");
  const archivedDone = queueItemWithStatus(8, "completed", {
    archiveState: "running",
  });
  const erroredArchiveQueued = queueItemWithStatus(9, "error", {
    archiveState: "queued",
  });
  const canceledArchiveVerifying = queueItemWithStatus(10, "canceled", {
    archiveState: "verifying",
  });
  const items = [
    queued,
    expanding,
    downloading,
    paused,
    completed,
    error,
    canceled,
    archivedDone,
    erroredArchiveQueued,
    canceledArchiveVerifying,
  ];
  const ids = (list: { id: number }[]) => list.map((item) => item.id);

  it("returns every row in queue order for the all filter", () => {
    expect(ids(filterQueue(items, "all"))).toEqual([
      1, 2, 3, 4, 5, 6, 7, 8, 9, 10,
    ]);
  });

  it("keeps queued and expanding rows for the queued filter", () => {
    expect(ids(filterQueue(items, "queued"))).toEqual([1, 2]);
  });

  it("keeps active downloads, paused rows and rows with a running archive", () => {
    expect(ids(filterQueue(items, "active"))).toEqual([
      1, 2, 3, 4, 8, 9, 10,
    ]);
  });

  it("keeps only completed rows for the done filter", () => {
    expect(ids(filterQueue(items, "done"))).toEqual([5, 8]);
  });

  it("returns a new array and never mutates the queue", () => {
    const snapshot = [...items];
    const result = filterQueue(items, "all");
    expect(result).not.toBe(items);
    expect(items).toEqual(snapshot);
    expect(filterQueue([], "queued")).toEqual([]);
  });

  it("preserves the filter contract for every QueueFilter value", () => {
    const filters: QueueFilter[] = ["all", "queued", "active", "done"];
    for (const filter of filters) {
      expect(filterQueue(items, filter).every((item) => items.includes(item))).toBe(
        true,
      );
    }
  });
});

describe("optimistic pending rows", () => {
  const items = [queueItem({ id: 1 }), queueItem({ id: 2 })];
  const pending = [
    { id: 2, url: "https://example.com/two" },
    { id: 3, url: "https://example.com/three" },
    { id: 4, url: "https://example.com/four" },
  ];

  it("hides pending rows once the real queue item exists", () => {
    expect(visiblePendingRows(items, pending, "all")).toEqual([
      pending[1],
      pending[2],
    ]);
  });

  it("keeps pending rows for the queued and active filters", () => {
    expect(visiblePendingRows(items, pending, "queued")).toEqual([
      pending[1],
      pending[2],
    ]);
    expect(visiblePendingRows(items, pending, "active")).toEqual([
      pending[1],
      pending[2],
    ]);
  });

  it("never shows pending rows on the done filter", () => {
    expect(visiblePendingRows(items, pending, "done")).toEqual([]);
  });

  it("keeps every pending row when the queue has not caught up yet", () => {
    const result = visiblePendingRows([], pending, "all");
    expect(result).toEqual(pending);
    expect(result[0]).toBe(pending[0]);
  });
});

describe("queue merge helpers", () => {
  it("compares every field in sameItem", () => {
    const item = queueItem({ id: 1, title: "one", mirrors: ["a"] });
    expect(sameItem(item, item)).toBe(true);
    expect(sameItem(item, { ...item })).toBe(true);
    expect(sameItem(item, { ...item, title: "changed" })).toBe(false);
    expect(sameItem(item, { ...item, downloadedBytes: 1 })).toBe(false);
    // Mirrors are compared by reference, matching the immutable backend rows.
    expect(sameItem(item, { ...item, mirrors: ["a"] })).toBe(false);
    const withExtra = { ...item, extra: true } as typeof item;
    expect(sameItem(withExtra, item)).toBe(false);
  });

  it("returns the previous array when a refresh returns identical rows", () => {
    const first = queueItem({ id: 1, title: "one" });
    const second = queueItem({ id: 2, title: "two" });
    const current = [first, second];
    const next = [{ ...first }, { ...second }];
    expect(mergeQueue(current, next)).toBe(current);
  });

  it("reuses unchanged rows and swaps only the row that changed", () => {
    const first = queueItem({ id: 1, title: "one" });
    const second = queueItem({ id: 2, title: "two" });
    const current = [first, second];
    const changed = { ...second, status: "downloading" as const };
    const merged = mergeQueue(current, [{ ...first }, changed]);
    expect(merged).not.toBe(current);
    expect(merged[0]).toBe(first);
    expect(merged[1]).toBe(changed);
  });

  it("treats a fresh mirrors array as a changed row (shallow field compare)", () => {
    const first = queueItem({ id: 1, title: "one" });
    const fresh = { ...first, mirrors: [...first.mirrors] };
    expect(sameItem(first, fresh)).toBe(false);
    const current = [first];
    const merged = mergeQueue(current, [fresh]);
    expect(merged).not.toBe(current);
    expect(merged[0]).toBe(fresh);
  });

  it("maps rows by id when the queue grows, shrinks or is reordered", () => {
    const first = queueItem({ id: 1, title: "one" });
    const second = queueItem({ id: 2, title: "two" });
    const third = queueItem({ id: 3, title: "three" });
    const current = [first, second];

    const grown = mergeQueue(current, [{ ...first }, { ...second }, third]);
    expect(grown).toEqual([first, second, third]);
    expect(grown[0]).toBe(first);
    expect(grown[1]).toBe(second);
    expect(grown[2]).toBe(third);

    const shrunk = mergeQueue(current, [{ ...second }]);
    expect(shrunk).toEqual([second]);
    expect(shrunk[0]).toBe(second);

    const reordered = mergeQueue(current, [{ ...second }, { ...first }]);
    expect(reordered).toEqual([second, first]);
    expect(reordered[0]).toBe(second);
    expect(reordered[1]).toBe(first);
  });
});

describe("URL and host helpers", () => {
  it("accepts a paste only when it is exactly one http(s) URL", () => {
    expect(singleHttpUrl("https://example.com/video?v=1")).toBe(
      "https://example.com/video?v=1",
    );
    expect(singleHttpUrl("  http://example.com/file.zip  ")).toBe(
      "http://example.com/file.zip",
    );
    expect(singleHttpUrl("https://example.com:8443/a/b")).toBe(
      "https://example.com:8443/a/b",
    );

    expect(singleHttpUrl("")).toBeNull();
    expect(singleHttpUrl("   ")).toBeNull();
    expect(singleHttpUrl("not a url")).toBeNull();
    expect(singleHttpUrl("ftp://example.com/file")).toBeNull();
    expect(singleHttpUrl("file:///tmp/video.mp4")).toBeNull();
    expect(singleHttpUrl("javascript:alert(1)")).toBeNull();
    expect(singleHttpUrl("https://user:pass@example.com/file")).toBeNull();
    expect(singleHttpUrl("https://user@example.com/file")).toBeNull();
    expect(singleHttpUrl("https://example.com/a\nhttps://example.com/b")).toBeNull();
    expect(singleHttpUrl("https://example.com/a https://example.com/b")).toBeNull();
    expect(singleHttpUrl("https://")).toBeNull();
    expect(singleHttpUrl(`https://example.com/${"a".repeat(8200)}`)).toBeNull();
  });

  it("matches site profiles by exact host or subdomain, ignoring www and case", () => {
    expect(hostMatches("youtube.com", "youtube.com")).toBe(true);
    expect(hostMatches("youtube.com", "www.youtube.com")).toBe(true);
    expect(hostMatches("www.youtube.com", "m.youtube.com")).toBe(true);
    expect(hostMatches(" YouTube.COM ", " WWW.YouTube.com ")).toBe(true);

    expect(hostMatches("youtube.com", "notyoutube.com")).toBe(false);
    expect(hostMatches("youtube.com", "youtube.com.evil.com")).toBe(false);
    expect(hostMatches("m.youtube.com", "www.youtube.com")).toBe(false);
    expect(hostMatches("", "youtube.com")).toBe(false);
    expect(hostMatches("youtube.com", "")).toBe(false);
    expect(hostMatches("   ", "   ")).toBe(false);
  });

  it("extracts lowercase hosts and falls back cleanly", () => {
    expect(urlHost("https://WWW.Example.com:8443/path")).toBe("www.example.com");
    expect(urlHost("not a url")).toBe("");
    expect(urlHost("")).toBe("");

    expect(hostOf("https://Example.com:8443/path")).toBe("example.com");
    expect(hostOf("not a url")).toBe("not a url");
    expect(hostOf("")).toBe("");
  });

  it("parses saved site profiles defensively", () => {
    const profile = {
      id: "p1",
      host: "youtube.com",
      preset: "1080p",
      engine: "ytdlp",
      connections: 8,
      downloadDir: "/downloads",
      compress: false,
      format: "zip",
      level: "fast",
      deleteOriginals: false,
    };
    expect(parseProfiles(JSON.stringify([profile]))).toEqual([profile]);
    expect(parseProfiles("")).toEqual([]);
    expect(parseProfiles("{bad json")).toEqual([]);
    expect(parseProfiles("null")).toEqual([]);
    expect(parseProfiles("{}")).toEqual([]);
    expect(parseProfiles("42")).toEqual([]);
    expect(parseProfiles('"youtube.com"')).toEqual([]);
  });

  it("maps stored thumbnails to WebView sources", () => {
    expect(thumbnailSource("")).toBe("");
    expect(thumbnailSource("   ")).toBe("");
    expect(thumbnailSource("https://example.com/thumb.jpg")).toBe("");
    expect(thumbnailSource("HTTP://EXAMPLE.COM/thumb.jpg")).toBe("");
    expect(thumbnailSource("  data:image/png;base64,abc  ")).toBe(
      "data:image/png;base64,abc",
    );
    expect(thumbnailSource("blob:https://example.com/123")).toBe(
      "blob:https://example.com/123",
    );
    expect(thumbnailSource("asset://localhost/thumb.jpg")).toBe(
      "asset://localhost/thumb.jpg",
    );
    // Outside Tauri local paths pass through unchanged.
    expect(thumbnailSource("/home/user/Downloads/thumb.jpg")).toBe(
      "/home/user/Downloads/thumb.jpg",
    );
    expect(thumbnailSource("C:\\Users\\demo\\thumb.jpg")).toBe(
      "C:\\Users\\demo\\thumb.jpg",
    );
  });
});

describe("archive and category row helpers", () => {
  it("finds the archive job that belongs to a queue row", () => {
    const item = queueItem({ batchId: "batch-1", groupId: "batch-1.2" });
    const anyGroup = archiveJob({ id: 7, batchId: "batch-1", groupId: "", state: "running" });
    expect(jobForItem(item, [anyGroup])).toBe(anyGroup);

    const sameGroup = archiveJob({
      id: 8,
      batchId: "batch-1",
      groupId: "batch-1.2",
      state: "queued",
    });
    expect(jobForItem(item, [sameGroup])).toBe(sameGroup);

    const otherGroup = archiveJob({
      id: 9,
      batchId: "batch-1",
      groupId: "batch-1.9",
      state: "running",
    });
    expect(jobForItem(item, [otherGroup])).toBeUndefined();

    const otherBatch = archiveJob({
      id: 10,
      batchId: "batch-2",
      groupId: "batch-1.2",
      state: "running",
    });
    expect(jobForItem(item, [otherBatch])).toBeUndefined();
  });

  it("skips canceled and failed archive jobs and returns the first live match", () => {
    const item = queueItem({ batchId: "batch-1", groupId: "g" });
    const canceled = archiveJob({ id: 1, batchId: "batch-1", state: "canceled" });
    const failed = archiveJob({ id: 2, batchId: "batch-1", state: "failed" });
    const running = archiveJob({ id: 3, batchId: "batch-1", state: "running" });
    const done = archiveJob({ id: 4, batchId: "batch-1", state: "done" });
    expect(jobForItem(item, [canceled, failed, running, done])).toBe(running);
    expect(jobForItem(item, [canceled, failed])).toBeUndefined();
    expect(jobForItem(item, [running])).toBe(running);
  });

  it("maps categories to css classes and fallback labels", () => {
    expect(categoryClass("Programs")).toBe("cat-programs");
    expect(categoryClass("videos")).toBe("cat-videos");
    expect(categoryClass("AUDIO")).toBe("cat-audio");
    expect(categoryClass("Documents")).toBe("cat-documents");
    expect(categoryClass("Compressed")).toBe("cat-compressed");
    expect(categoryClass("Images")).toBe("cat-images");
    expect(categoryClass("Other")).toBe("cat-other");
    expect(categoryClass("")).toBe("cat-other");

    expect(thumbLabel(queueItem({ category: "Videos" }))).toBe("VID");
    expect(thumbLabel(queueItem({ category: "audio" }))).toBe("AUD");
    expect(thumbLabel(queueItem({ category: "Images" }))).toBe("IMG");
    expect(thumbLabel(queueItem({ category: "Documents" }))).toBe("DOC");
    expect(thumbLabel(queueItem({ category: "Programs" }))).toBe("APP");
    expect(thumbLabel(queueItem({ category: "Compressed" }))).toBe("ZIP");
    expect(thumbLabel(queueItem({ category: "Other" }))).toBe("FILE");
  });
});

describe("history helpers", () => {
  it("derives the history fallback mark from the file extension", () => {
    expect(
      historyMark(historyItem({ filePath: "/home/u/Downloads/archive.tar.gz" })),
    ).toBe("GZ");
    expect(historyMark(historyItem({ filePath: "/tmp/MOVIE.MP4" }))).toBe(
      "MP4",
    );
    expect(
      historyMark(historyItem({ filePath: "", title: "lecture.webm" })),
    ).toBe("WEBM");
    expect(
      historyMark(
        historyItem({
          filePath: "",
          title: "",
          url: "https://example.com/clip.mp4?token=1",
        }),
      ),
    ).toBe("MP4");
    expect(historyMark(historyItem({ filePath: "/tmp/index.xhtml" }))).toBe(
      "XHTM",
    );
    expect(historyMark(historyItem({ filePath: "/tmp/a.ts" }))).toBe("TS");
  });

  it("falls back to FILE when the path has no usable extension", () => {
    expect(historyMark(historyItem({ filePath: "/tmp/README" }))).toBe("FILE");
    expect(historyMark(historyItem({ filePath: "/tmp/README", title: "clip.mp4" }))).toBe(
      "FILE",
    );
    expect(historyMark(historyItem({ filePath: "/tmp/file.c" }))).toBe("FILE");
    expect(historyMark(historyItem({ filePath: "/tmp/file.longext" }))).toBe(
      "FILE",
    );
    expect(
      historyMark(historyItem({ filePath: "", title: "", url: "" })),
    ).toBe("FILE");
  });
});

describe("sidebar sparkline aggregation", () => {
  it("sums equal-length sparkline series sample by sample", () => {
    expect(totalSeries({ 1: [1, 2, 3], 2: [10, 20, 30] })).toEqual([11, 22, 33]);
    expect(totalSeries({ 1: [] as number[], 2: [5, 6] })).toEqual([5, 6]);
  });

  it("returns an empty series when no samples exist", () => {
    expect(totalSeries({})).toEqual([]);
    expect(totalSeries({ 1: [], 2: [] })).toEqual([]);
  });

  it("caps the aggregate series at 48 samples", () => {
    const long = Array.from({ length: 60 }, (_, index) => index);
    expect(totalSeries({ 1: long })).toHaveLength(48);
    const forty = Array.from({ length: 40 }, (_, index) => index);
    expect(totalSeries({ 1: forty })).toHaveLength(40);
  });
});
