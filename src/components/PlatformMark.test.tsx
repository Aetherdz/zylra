import { renderToStaticMarkup } from "react-dom/server";
import { describe, expect, it } from "vitest";
import { PlatformMark, platformOf } from "./PlatformMark";

describe("platformOf", () => {
  it.each([
    ["https://www.youtube.com/watch?v=abc", "youtube"],
    ["https://youtu.be/abc", "youtube"],
    ["https://www.instagram.com/reel/Cxyz123/", "instagram"],
    ["https://www.tiktok.com/@user/video/7723505000319585556", "tiktok"],
    ["https://vm.tiktok.com/ZMabc/", "tiktok"],
    ["https://www.facebook.com/watch/?v=123", "facebook"],
    ["https://fb.watch/abc/", "facebook"],
    ["https://x.com/user/status/1", "x"],
    ["https://twitter.com/user/status/1", "x"],
    ["https://vimeo.com/123", "vimeo"],
    ["https://www.reddit.com/r/videos/comments/1", "reddit"],
    ["https://www.twitch.tv/channel", "twitch"],
    ["https://t.me/channel", "telegram"],
  ])("detects %s as %s", (url, expected) => {
    expect(platformOf(url)).toBe(expected);
  });

  it("does not match lookalike hosts or non-platform links", () => {
    expect(platformOf("https://notyoutube.com/watch?v=1")).toBeNull();
    expect(platformOf("https://youtube.com.evil.example/watch?v=1")).toBeNull();
    expect(platformOf("https://example.com/file.iso")).toBeNull();
    expect(platformOf("not a url")).toBeNull();
  });
});

describe("PlatformMark", () => {
  it.each([
    ["youtube", "#e12a2d", 'viewBox="0 0 65 44"'],
    ["instagram", "zl-ig-grad", 'viewBox="0 0 48 48"'],
    ["tiktok", "#25f4ee", 'viewBox="0 0 48 48"'],
    ["facebook", "#1877f2", 'viewBox="0 0 48 48"'],
  ] as const)("renders the %s brand mark", (id, color, viewBox) => {
    const markup = renderToStaticMarkup(<PlatformMark id={id} />);
    expect(markup).toContain(viewBox);
    expect(markup).toContain(color);
    expect(markup).toContain('aria-hidden="true"');
  });

  it("falls back to a generic video mark for unknown sites", () => {
    const markup = renderToStaticMarkup(<PlatformMark id={null} />);
    expect(markup).toContain("#11323f");
  });
});
