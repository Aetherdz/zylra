// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it } from "vitest";
import { PlatformMark } from "./PlatformMark";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

afterEach(() => {
  document.body.innerHTML = "";
});

describe("PlatformMark gradient ids", () => {
  it("gives each Instagram mark a distinct gradient reference", () => {
    const container = document.createElement("div");
    document.body.append(container);
    const root = createRoot(container);
    act(() => {
      root.render(
        <>
          <PlatformMark id="instagram" />
          <PlatformMark id="instagram" />
        </>,
      );
    });

    const gradients = Array.from(
      container.querySelectorAll("linearGradient"),
    ).map((node) => node.id);
    expect(gradients).toHaveLength(2);
    expect(new Set(gradients).size).toBe(2);

    const fills = Array.from(container.querySelectorAll("rect")).map(
      (node) => node.getAttribute("fill") ?? "",
    );
    for (const gradient of gradients) {
      expect(fills).toContain(`url(#${gradient})`);
    }

    act(() => root.unmount());
  });
});
