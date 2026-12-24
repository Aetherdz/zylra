import { describe, expect, it } from "vitest";
import {
  TAB_STORAGE_KEY,
  TABS,
  parseTab,
  persistTab,
  readStoredTab,
} from "./tabs";

function memoryStorage(initial: Record<string, string> = {}) {
  const values = new Map(Object.entries(initial));
  return {
    values,
    getItem: (key: string) => values.get(key) ?? null,
    setItem: (key: string, value: string) => {
      values.set(key, value);
    },
  };
}

describe("persisted active tab", () => {
  it("accepts every known tab", () => {
    for (const tab of TABS) {
      expect(parseTab(tab)).toBe(tab);
      expect(readStoredTab(memoryStorage({ [TAB_STORAGE_KEY]: tab }))).toBe(tab);
    }
  });

  it("falls back to downloads for missing or unknown values", () => {
    for (const value of [null, undefined, "", "unknown", "Downloads", " downloads"]) {
      expect(parseTab(value)).toBe("downloads");
    }
    expect(readStoredTab(memoryStorage())).toBe("downloads");
    expect(readStoredTab(memoryStorage({ [TAB_STORAGE_KEY]: "bogus" }))).toBe(
      "downloads",
    );
  });

  it("stores the active tab under the stable zylra-tab key", () => {
    const storage = memoryStorage();
    persistTab(storage, "history");
    expect(storage.getItem("zylra-tab")).toBe("history");
    expect(readStoredTab(storage)).toBe("history");
    persistTab(storage, "extension");
    expect(readStoredTab(storage)).toBe("extension");
  });
});
