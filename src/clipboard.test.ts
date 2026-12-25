import { describe, expect, it } from "vitest";
import { clipboardCandidate, singleHttpUrl } from "./clipboard";

describe("singleHttpUrl", () => {
  it("accepts one trimmed http or https URL", () => {
    expect(singleHttpUrl("https://example.com/video?v=1")).toBe(
      "https://example.com/video?v=1",
    );
    expect(singleHttpUrl("  http://example.com/file.zip  ")).toBe(
      "http://example.com/file.zip",
    );
    expect(singleHttpUrl("https://example.com:8443/a/b")).toBe(
      "https://example.com:8443/a/b",
    );
  });

  it("rejects empty text, other schemes and multiple links", () => {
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
});

describe("clipboardCandidate", () => {
  it("never offers a URL while watching is disabled", () => {
    expect(
      clipboardCandidate("first", "https://example.com/file.zip", false),
    ).toBeNull();
  });

  it("treats the first read as a baseline only", () => {
    expect(
      clipboardCandidate(null, "https://example.com/file.zip", true),
    ).toBeNull();
  });

  it("dedupes unchanged clipboard text", () => {
    expect(
      clipboardCandidate(
        "https://example.com/file.zip",
        "https://example.com/file.zip",
        true,
      ),
    ).toBeNull();
    expect(clipboardCandidate("some text", "some text", true)).toBeNull();
  });

  it("offers a single URL only after the clipboard changes", () => {
    expect(
      clipboardCandidate(
        "previous text",
        "  https://example.com/file.zip  ",
        true,
      ),
    ).toBe("https://example.com/file.zip");
  });

  it("ignores changed text that is not exactly one http(s) URL", () => {
    expect(clipboardCandidate("previous", "", true)).toBeNull();
    expect(clipboardCandidate("previous", "just words", true)).toBeNull();
    expect(
      clipboardCandidate(
        "previous",
        "https://example.com/a\nhttps://example.com/b",
        true,
      ),
    ).toBeNull();
    expect(
      clipboardCandidate("previous", "ftp://example.com/file.zip", true),
    ).toBeNull();
    expect(
      clipboardCandidate(
        "previous",
        `https://example.com/${"a".repeat(8200)}`,
        true,
      ),
    ).toBeNull();
  });
});
