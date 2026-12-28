// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { TFunction } from "../i18n";
import type { MediaStreamInfo } from "../types";

const { apiMock } = vi.hoisted(() => ({
  apiMock: {
    openDownloadedFile: vi.fn(async () => undefined),
    openHistoryFile: vi.fn(async () => undefined),
    openExternalPath: vi.fn(async () => undefined),
    setPlayerFullscreen: vi.fn(async () => undefined),
  },
}));

vi.mock("../api", () => ({
  api: apiMock,
  isTauri: false,
  thumbnailSource: () => "",
}));

import { MediaPlayerModal } from "./MediaPlayerModal";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

const t = ((key: string, vars?: Record<string, string | number>) => {
  if (!vars) return key;
  return `${key}:${Object.values(vars).join(",")}`;
}) as unknown as TFunction;

const cleanups: Array<() => void> = [];

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  apiMock.openDownloadedFile.mockClear();
  apiMock.openHistoryFile.mockClear();
  apiMock.openExternalPath.mockClear();
  document.body.innerHTML = "";
  document.body.style.overflow = "";
});

function mountPlayer(
  source: MediaStreamInfo["source"],
  onClose = vi.fn(),
) {
  const media: MediaStreamInfo = {
    url: "http://127.0.0.1:1234/media?kind=queue&id=7",
    mime: "video/mp4",
    title: "clip.mp4",
    isAudio: false,
    transcoded: false,
    filePath: "/downloads/clip.mp4",
    thumbnail: "",
    subtitles: [],
    backend: "html5",
    source,
  };
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  act(() => {
    root.render(
      <MediaPlayerModal t={t} media={media} onClose={onClose} notify={vi.fn()} />,
    );
  });
  cleanups.push(() => {
    act(() => root.unmount());
    container.remove();
  });
  return { container, onClose };
}

function click(element: Element) {
  act(() => {
    (element as HTMLElement).click();
  });
}

describe("MediaPlayerModal", () => {
  it("renders into a full-screen portal on document.body and locks scroll", () => {
    const { container } = mountPlayer({ kind: "queue", id: 7 });
    expect(container.querySelector(".player-screen")).toBeNull();
    const backdrop = document.body.querySelector(".player-screen-backdrop");
    expect(backdrop).not.toBeNull();
    expect(document.body.style.overflow).toBe("hidden");
  });

  it("opens queue items with the default player from the error state", () => {
    mountPlayer({ kind: "queue", id: 7 });
    const video = document.body.querySelector("video");
    expect(video).not.toBeNull();
    act(() => {
      video!.dispatchEvent(new Event("error"));
    });
    const fallback = document.body.querySelector(".player-fallback");
    expect(fallback).not.toBeNull();
    expect(fallback!.textContent).toContain("cannotPlayInApp");
    const button = fallback!.querySelector("button");
    expect(button).not.toBeNull();
    expect(button!.textContent).toContain("openWithDefaultPlayer");
    click(button!);
    expect(apiMock.openDownloadedFile).toHaveBeenCalledWith(7);
    expect(apiMock.openHistoryFile).not.toHaveBeenCalled();
  });

  it("opens history items with the default player from the top bar", () => {
    mountPlayer({ kind: "history", id: 42 });
    const buttons = Array.from(
      document.body.querySelectorAll<HTMLButtonElement>(".player-head-actions button"),
    );
    const openButton = buttons.find((button) =>
      button.textContent?.includes("openWithDefaultPlayer"),
    );
    expect(openButton).toBeDefined();
    click(openButton!);
    expect(apiMock.openHistoryFile).toHaveBeenCalledWith(42);
    expect(apiMock.openDownloadedFile).not.toHaveBeenCalled();
  });

  it("closes on Escape", () => {
    const { onClose } = mountPlayer({ kind: "queue", id: 7 });
    act(() => {
      window.dispatchEvent(new KeyboardEvent("keydown", { key: "Escape" }));
    });
    expect(onClose).toHaveBeenCalledTimes(1);
  });
});
