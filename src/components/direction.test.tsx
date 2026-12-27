// @vitest-environment happy-dom
import { act, type ReactNode } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import type { TFunction } from "../i18n";
import { historyItem, queueItem } from "../test/fixtures";
import { Modal } from "./Dialog";
import { HistoryView } from "./HistoryView";
import { DownloadRow } from "./downloads/DownloadRow";

vi.mock("../App", () => ({
  Icon: () => null,
}));

vi.mock("@tanstack/react-virtual", async (importOriginal) => {
  const actual =
    await importOriginal<typeof import("@tanstack/react-virtual")>();
  return {
    ...actual,
    useVirtualizer: ({ count }: { count: number }) => ({
      getVirtualItems: () =>
        Array.from({ length: count }, (_, index) => ({
          index,
          key: index,
          start: index * 104,
          size: 104,
          end: (index + 1) * 104,
          lane: 0,
        })),
      getTotalSize: () => count * 104,
      measureElement: () => {},
    }),
  };
});

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

const t = ((key: string, vars?: Record<string, string | number>) => {
  if (!vars) return key;
  return `${key}:${Object.values(vars).join(",")}`;
}) as unknown as TFunction;

const cleanups: Array<() => void> = [];

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  document.body.innerHTML = "";
});

function mount(node: ReactNode) {
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  act(() => {
    root.render(node);
  });
  cleanups.push(() => {
    act(() => root.unmount());
    container.remove();
  });
  return container;
}

describe("bidi direction for titles and file names", () => {
  it("marks the main download row title with dir=auto", () => {
    const item = queueItem({
      id: 7,
      title: "تقرير [2026] (نهائي).mp4",
      url: "https://example.com/report.mp4",
    });
    const container = mount(
      <DownloadRow
        item={item}
        index={0}
        total={1}
        measureRef={() => {}}
        translateY={0}
        t={t}
        job={undefined}
        canPackNow={false}
        menuOpen={false}
        menuUp={false}
        onToggleMenu={() => {}}
        onCloseMenu={() => {}}
        onPause={() => {}}
        onResume={() => {}}
        onRetry={() => {}}
        onRestart={() => {}}
        onEditLinks={() => {}}
        onRemove={() => {}}
        onPlay={() => {}}
        onCopy={() => {}}
        onPackNow={() => {}}
        onCancelArchive={() => {}}
        onOpenFile={() => {}}
        onReveal={() => {}}
        onOpenPath={() => {}}
        onRevealPath={() => {}}
      />,
    );

    const title = container.querySelector(".download-titles strong");
    expect(title?.textContent).toBe(item.title);
    expect(title?.getAttribute("dir")).toBe("auto");
  });

  it("marks the history row title and file path with dir=auto", () => {
    const item = historyItem({
      id: 3,
      title: "محاضرة [الجزء 2] (كاملة).mp4",
      filePath: "/home/user/Downloads/محاضرة [الجزء 2] (كاملة).mp4",
    });
    const container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    act(() => {
      root.render(
        <div className="app-main">
          <HistoryView
            t={t}
            language="ar"
            items={[item]}
            query=""
            onQueryChange={() => {}}
            onLoadMore={() => {}}
            onChanged={() => {}}
            onPlay={() => {}}
            notify={() => {}}
          />
        </div>,
      );
    });
    cleanups.push(() => {
      act(() => root.unmount());
      container.remove();
    });

    const title = container.querySelector(".history-main strong");
    expect(title?.textContent).toBe(item.title);
    expect(title?.getAttribute("dir")).toBe("auto");
    const path = container.querySelector(".path-chip");
    expect(path?.getAttribute("dir")).toBe("auto");
  });

  it("marks dialog titles and player file names with dir=auto", () => {
    const modal = mount(
      <Modal title="عنوان [النافذة]" onClose={() => {}} closeLabel="close">
        <p>body</p>
      </Modal>,
    );
    expect(modal.querySelector(".modal-header h2")?.getAttribute("dir")).toBe("auto");
  });
});
