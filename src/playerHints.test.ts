import { describe, expect, it } from "vitest";
import { splitPlayerHints } from "./playerHints";

describe("splitPlayerHints", () => {
  it("splits chips on the middle dot and trims them", () => {
    expect(
      splitPlayerHints("Space/K play or pause · J/L seek 10s · F fullscreen", false),
    ).toEqual(["Space/K play or pause", "J/L seek 10s", "F fullscreen"]);
  });

  it("drops the fullscreen chip for audio in every locale pattern", () => {
    expect(
      splitPlayerHints(
        "Space/K play or pause · J/L seek 10s · M mute · F fullscreen",
        true,
      ),
    ).toEqual(["Space/K play or pause", "J/L seek 10s", "M mute"]);
    expect(splitPlayerHints("مسافة أو K للتشغيل · F لملء الشاشة", true)).toEqual([
      "مسافة أو K للتشغيل",
    ]);
    expect(splitPlayerHints("Пробел/K — играть · F — полный экран", true)).toEqual([
      "Пробел/K — играть",
    ]);
  });

  it("keeps tokens that only start with F when they are not the fullscreen chip", () => {
    expect(splitPlayerHints("Forward 10s · F fullscreen", true)).toEqual([
      "Forward 10s",
    ]);
  });
});
