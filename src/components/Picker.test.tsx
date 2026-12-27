// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, describe, expect, it, vi } from "vitest";
import { Picker } from "./Picker";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

const cleanups: Array<() => void> = [];

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
  document.body.innerHTML = "";
});

function mountPicker() {
  const onChange = vi.fn();
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  act(() => {
    root.render(
      <Picker
        value="1"
        options={[
          { value: "1", label: "1.0x" },
          { value: "1.5", label: "1.5x" },
        ]}
        onChange={onChange}
        ariaLabel="Speed"
      />,
    );
  });
  cleanups.push(() => {
    act(() => root.unmount());
    container.remove();
  });
  const trigger = container.querySelector<HTMLButtonElement>(".picker-trigger");
  if (!trigger) throw new Error("picker trigger is missing");
  return { container, trigger, onChange };
}

describe("Picker", () => {
  it("closes the open menu on Escape without letting the key reach the window", () => {
    const { container, trigger } = mountPicker();
    let windowEscapes = 0;
    const onWindowKey = (event: KeyboardEvent) => {
      if (event.key === "Escape") windowEscapes += 1;
    };
    window.addEventListener("keydown", onWindowKey);

    act(() => {
      trigger.click();
    });
    expect(document.body.querySelector('[role="option"]')).not.toBeNull();
    trigger.focus();

    act(() => {
      trigger.dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "Escape",
          bubbles: true,
          cancelable: true,
        }),
      );
    });

    expect(document.body.querySelector('[role="option"]')).toBeNull();
    expect(
      container.querySelector(".picker-trigger")?.getAttribute("aria-expanded"),
    ).toBe("false");
    expect(windowEscapes).toBe(0);

    // Once the menu is closed, Escape is left for the surrounding surface.
    act(() => {
      trigger.dispatchEvent(
        new KeyboardEvent("keydown", {
          key: "Escape",
          bubbles: true,
          cancelable: true,
        }),
      );
    });
    expect(windowEscapes).toBe(1);
    window.removeEventListener("keydown", onWindowKey);
  });

  it("still closes from the keyboard and keeps option selection working", () => {
    const { trigger, onChange } = mountPicker();
    act(() => {
      trigger.click();
    });
    const option = Array.from(
      document.body.querySelectorAll<HTMLButtonElement>('[role="option"]'),
    ).find((button) => button.textContent === "1.5x");
    expect(option).toBeTruthy();
    act(() => {
      option!.click();
    });
    expect(onChange).toHaveBeenCalledWith("1.5");
    expect(document.body.querySelector('[role="option"]')).toBeNull();
  });
});
