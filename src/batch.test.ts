import { describe, expect, it } from "vitest";
import { batchSummary, expandBatchPattern, hasBatchPattern } from "./batch";

describe("expandBatchPattern", () => {
  it("leaves a plain URL unchanged and unpatterned", () => {
    const result = expandBatchPattern("https://example.com/video.mp4");
    expect(result.urls).toEqual(["https://example.com/video.mp4"]);
    expect(result.error).toBeNull();
    expect(result.pattern).toBe(false);
  });

  it("expands a single range ascending and inclusive", () => {
    const result = expandBatchPattern("https://example.com/img[1-4].png");
    expect(result.error).toBeNull();
    expect(result.pattern).toBe(true);
    expect(result.urls).toEqual([
      "https://example.com/img1.png",
      "https://example.com/img2.png",
      "https://example.com/img3.png",
      "https://example.com/img4.png",
    ]);
  });

  it("expands ranges in the query and trims the input", () => {
    expect(
      expandBatchPattern("  https://example.com/file?part=[1-3]  ").urls,
    ).toEqual([
      "https://example.com/file?part=1",
      "https://example.com/file?part=2",
      "https://example.com/file?part=3",
    ]);
  });

  it("preserves zero padding to the start token width", () => {
    expect(
      expandBatchPattern("https://example.com/f[001-003].bin").urls,
    ).toEqual([
      "https://example.com/f001.bin",
      "https://example.com/f002.bin",
      "https://example.com/f003.bin",
    ]);
    const wide = expandBatchPattern("https://example.com/[001-100].bin").urls;
    expect(wide).toHaveLength(100);
    expect(wide[0]).toBe("https://example.com/001.bin");
    expect(wide[99]).toBe("https://example.com/100.bin");
    expect(expandBatchPattern("https://example.com/[01-03]").urls).toEqual([
      "https://example.com/01",
      "https://example.com/02",
      "https://example.com/03",
    ]);
  });

  it("builds a Cartesian product with the leftmost range slowest", () => {
    expect(
      expandBatchPattern("https://example.com/[1-2]/[1-3].bin").urls,
    ).toEqual([
      "https://example.com/1/1.bin",
      "https://example.com/1/2.bin",
      "https://example.com/1/3.bin",
      "https://example.com/2/1.bin",
      "https://example.com/2/2.bin",
      "https://example.com/2/3.bin",
    ]);
  });

  it("leaves IPv6 host brackets untouched and does not expand the fragment", () => {
    expect(
      expandBatchPattern("http://[::1]/f[001-002].bin").urls,
    ).toEqual(["http://[::1]/f001.bin", "http://[::1]/f002.bin"]);
    expect(
      expandBatchPattern("https://example.com/f[1-2]#part[3-4]").urls,
    ).toEqual([
      "https://example.com/f1#part[3-4]",
      "https://example.com/f2#part[3-4]",
    ]);
  });

  it("keeps malformed groups literal", () => {
    for (const url of [
      "https://example.com/[abc]",
      "https://example.com/[1-]",
      "https://example.com/[-2]",
      "https://example.com/[1-2-3]",
      "https://example.com/[]",
    ]) {
      const result = expandBatchPattern(url);
      expect(result.error).toBeNull();
      expect(result.pattern).toBe(false);
      expect(result.urls).toEqual([url]);
    }
  });

  it("rejects descending ranges as invalid", () => {
    const result = expandBatchPattern("https://example.com/[3-2].bin");
    expect(result.error).toBe("url.pattern_invalid");
    expect(result.urls).toEqual([]);
    expect(result.pattern).toBe(true);
  });

  it("rejects absurd digit widths as invalid", () => {
    expect(
      expandBatchPattern("https://example.com/[00000000000000000001-2].bin")
        .error,
    ).toBe("url.pattern_invalid");
  });

  it("allows exactly 200 URLs and rejects more", () => {
    const cap = expandBatchPattern("https://example.com/[1-200].bin");
    expect(cap.error).toBeNull();
    expect(cap.urls).toHaveLength(200);
    expect(cap.urls[0]).toBe("https://example.com/1.bin");
    expect(cap.urls[199]).toBe("https://example.com/200.bin");

    expect(
      expandBatchPattern("https://example.com/[1-201].bin").error,
    ).toBe("url.too_many");
    expect(
      expandBatchPattern("https://example.com/[1-15]/[1-15].bin").error,
    ).toBe("url.too_many");
    const product = expandBatchPattern("https://example.com/[1-10]/[1-20].bin");
    expect(product.error).toBeNull();
    expect(product.urls).toHaveLength(200);
  });
});

describe("batchSummary", () => {
  it("counts plain URLs as one expansion per line and skips comments", () => {
    const summary = batchSummary(
      [
        "# comment",
        "https://example.com/a.zip",
        "",
        "https://example.com/b.zip",
      ].join("\n"),
    );
    expect(summary).toMatchObject({
      lines: 2,
      expanded: 2,
      invalid: false,
      tooMany: false,
      hasPattern: false,
      error: null,
    });
    expect(hasBatchPattern("https://example.com/a.zip")).toBe(false);
  });

  it("reports the expanded count for a valid pattern", () => {
    const summary = batchSummary("https://example.com/img[1-4].png");
    expect(summary).toMatchObject({
      lines: 1,
      expanded: 4,
      invalid: false,
      tooMany: false,
      hasPattern: true,
      error: null,
    });
    expect(hasBatchPattern("https://example.com/img[1-4].png")).toBe(true);
  });

  it("flags invalid and too-many patterns", () => {
    expect(batchSummary("https://example.com/[3-2].bin")).toMatchObject({
      lines: 1,
      invalid: true,
      tooMany: false,
      hasPattern: true,
      error: "url.pattern_invalid",
    });
    expect(batchSummary("https://example.com/[1-201].bin")).toMatchObject({
      lines: 1,
      invalid: true,
      tooMany: true,
      hasPattern: true,
      error: "url.too_many",
    });
  });

  it("sums valid lines alongside a broken pattern line", () => {
    const summary = batchSummary(
      "https://example.com/a.zip\nhttps://example.com/[3-2].bin",
    );
    expect(summary.lines).toBe(2);
    expect(summary.expanded).toBe(1);
    expect(summary.invalid).toBe(true);
  });
});
