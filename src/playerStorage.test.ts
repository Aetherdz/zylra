// @vitest-environment happy-dom
import { beforeEach, describe, expect, it } from "vitest";
import {
  MAX_POSITIONS,
  PLAYER_SPEEDS,
  POSITIONS_KEY,
  PREFS_KEY,
  baseName,
  formatTime,
  loadPositions,
  loadPrefs,
  mpvVolumeToUi,
  persistPosition,
  pickerValueToSpeed,
  resumeTarget,
  savePositions,
  savePrefs,
  speedToPickerValue,
  uiVolumeToMpv,
  type PlaybackPosition,
} from "./playerStorage";

beforeEach(() => {
  window.localStorage.clear();
});

describe("playerStorage prefs", () => {
  it("round-trips preferences and falls back to defaults when missing", () => {
    expect(loadPrefs()).toEqual({
      volume: 1,
      muted: false,
      speed: "1",
      loop: false,
    });
    savePrefs({ volume: 0.4, muted: true, speed: "1.25", loop: true });
    expect(loadPrefs()).toEqual({
      volume: 0.4,
      muted: true,
      speed: "1.25",
      loop: true,
    });
    expect(window.localStorage.getItem(PREFS_KEY)).toBe(
      JSON.stringify({ volume: 0.4, muted: true, speed: "1.25", loop: true }),
    );
  });

  it("cleans invalid preference fields", () => {
    window.localStorage.setItem(
      PREFS_KEY,
      JSON.stringify({ volume: 5, muted: "yes", speed: "9", loop: 1 }),
    );
    expect(loadPrefs()).toEqual({
      volume: 1,
      muted: true,
      speed: "1",
      loop: true,
    });

    window.localStorage.setItem(
      PREFS_KEY,
      JSON.stringify({ volume: "loud", muted: false, speed: "1.5", loop: false }),
    );
    expect(loadPrefs()).toEqual({
      volume: 1,
      muted: false,
      speed: "1.5",
      loop: false,
    });

    window.localStorage.setItem(PREFS_KEY, "{not json");
    expect(loadPrefs()).toEqual({
      volume: 1,
      muted: false,
      speed: "1",
      loop: false,
    });
  });

  it("exposes the same speed presets and labels as the HTML5 player", () => {
    expect(PLAYER_SPEEDS).toEqual([
      { value: "0.75", label: "0.75x" },
      { value: "1", label: "1.0x" },
      { value: "1.25", label: "1.25x" },
      { value: "1.5", label: "1.5x" },
      { value: "2", label: "2.0x" },
    ]);
  });
});

describe("playerStorage positions", () => {
  it("round-trips positions and cleans invalid entries", () => {
    savePositions({
      "/media/a.mp4": { t: 42, d: 120, at: 1000 },
      "/media/b.mp4": { t: 7, d: 30, at: 2000 },
    });
    expect(loadPositions()).toEqual({
      "/media/a.mp4": { t: 42, d: 120, at: 1000 },
      "/media/b.mp4": { t: 7, d: 30, at: 2000 },
    });

    window.localStorage.setItem(
      POSITIONS_KEY,
      JSON.stringify({
        good: { t: 12, d: "100", at: "50" },
        zero: { t: 0, d: 10, at: 1 },
        stringT: { t: "5", d: 10, at: 1 },
        negative: { t: -3, d: 10, at: 1 },
        missing: null,
        bare: { t: 5 },
      }),
    );
    expect(loadPositions()).toEqual({
      good: { t: 12, d: 100, at: 50 },
      bare: { t: 5, d: 0, at: 0 },
    });
  });

  it("lets invalid JSON fall back to an empty map", () => {
    window.localStorage.setItem(POSITIONS_KEY, "{oops");
    expect(loadPositions()).toEqual({});
    window.localStorage.setItem(POSITIONS_KEY, "null");
    expect(loadPositions()).toEqual({});
  });

  it("caps stored positions at 200 ordered by latest access", () => {
    const positions: Record<string, PlaybackPosition> = {};
    for (let index = 1; index <= 205; index += 1) {
      positions[`k-${index}`] = { t: 10, d: 100, at: index };
    }
    savePositions(positions);

    const raw = JSON.parse(
      window.localStorage.getItem(POSITIONS_KEY) ?? "{}",
    ) as Record<string, PlaybackPosition>;
    const keys = Object.keys(raw);
    expect(keys).toHaveLength(MAX_POSITIONS);
    expect(keys[0]).toBe("k-205");
    expect(keys[keys.length - 1]).toBe("k-6");
    expect(raw["k-1"]).toBeUndefined();
    expect(Object.keys(loadPositions())).toHaveLength(200);
  });

  it("persists, ignores early/near-end times and clears explicitly", () => {
    const positions: Record<string, PlaybackPosition> = {};

    persistPosition(positions, "/m.mp4", 0.5, 100);
    expect(positions["/m.mp4"]).toBeUndefined();
    expect(loadPositions()).toEqual({});

    persistPosition(positions, "/m.mp4", 12, 100);
    expect(positions["/m.mp4"]?.t).toBe(12);
    expect(positions["/m.mp4"]?.d).toBe(100);
    expect(positions["/m.mp4"]?.at).toBeGreaterThan(0);
    expect(loadPositions()["/m.mp4"]?.t).toBe(12);

    // Within the last two seconds: do not overwrite the existing resume point.
    persistPosition(positions, "/m.mp4", 99, 100);
    expect(positions["/m.mp4"]?.t).toBe(12);
    expect(loadPositions()["/m.mp4"]?.t).toBe(12);

    persistPosition(positions, "/m.mp4", 12, 100, true);
    expect(positions["/m.mp4"]).toBeUndefined();
    expect(loadPositions()["/m.mp4"]).toBeUndefined();
  });

  it("applies the HTML5 resume target rules", () => {
    expect(resumeTarget(null)).toBe(0);
    expect(resumeTarget(undefined)).toBe(0);
    expect(resumeTarget({ t: 5, d: 100, at: 1 })).toBe(0);
    expect(resumeTarget({ t: 5.01, d: 100, at: 1 })).toBe(5.01);
    expect(resumeTarget({ t: 40, d: 100, at: 1 })).toBe(40);
    // Duration unknown accepts any saved time past the five second guard.
    expect(resumeTarget({ t: 40, d: 0, at: 1 })).toBe(40);
    // Close to the end: saved.t >= duration - 5 rejects.
    expect(resumeTarget({ t: 95, d: 100, at: 1 })).toBe(0);
    expect(resumeTarget({ t: 94.9, d: 100, at: 1 })).toBe(94.9);
  });
});

describe("playerStorage formatting and conversions", () => {
  it("formats time and base names like the HTML5 modal", () => {
    expect(formatTime(0)).toBe("0:00");
    expect(formatTime(61.9)).toBe("1:01");
    expect(formatTime(3661)).toBe("1:01:01");
    expect(formatTime(-4)).toBe("0:00");
    expect(formatTime(Number.NaN)).toBe("0:00");
    expect(baseName("/home/user/Downloads/clip.mp4")).toBe("clip.mp4");
    expect(baseName("C:\\Users\\me\\clip.mkv")).toBe("clip.mkv");
    expect(baseName("")).toBe("");
  });

  it("converts volume between UI 0..1 and mpv 0..100", () => {
    expect(uiVolumeToMpv(1)).toBe(100);
    expect(uiVolumeToMpv(0.5)).toBe(50);
    expect(uiVolumeToMpv(0.555)).toBe(56);
    expect(uiVolumeToMpv(1.4)).toBe(100);
    expect(uiVolumeToMpv(-2)).toBe(0);
    expect(uiVolumeToMpv(Number.NaN)).toBe(0);

    expect(mpvVolumeToUi(0)).toBe(0);
    expect(mpvVolumeToUi(55)).toBe(0.55);
    expect(mpvVolumeToUi(100)).toBe(1);
    expect(mpvVolumeToUi(150)).toBe(1);
    expect(mpvVolumeToUi(-5)).toBe(0);
    expect(mpvVolumeToUi(Number.NaN)).toBe(0);
  });

  it("converts speed between picker strings and numbers", () => {
    expect(pickerValueToSpeed("1.25")).toBe(1.25);
    expect(pickerValueToSpeed("2")).toBe(2);
    expect(pickerValueToSpeed("1.1")).toBe(1.1);
    expect(pickerValueToSpeed("bogus")).toBe(1);
    expect(pickerValueToSpeed("0")).toBe(1);

    expect(speedToPickerValue(1)).toBe("1");
    expect(speedToPickerValue(1.0000001)).toBe("1");
    expect(speedToPickerValue(1.25)).toBe("1.25");
    expect(speedToPickerValue(0.75)).toBe("0.75");
    expect(speedToPickerValue(1.1)).toBe("1.1");
    expect(speedToPickerValue(1.333333)).toBe("1.333");
    expect(speedToPickerValue(0)).toBe("1");
  });
});
