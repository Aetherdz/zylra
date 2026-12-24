export const TAB_STORAGE_KEY = "zylra-tab";

export const TABS = ["downloads", "history", "extension", "settings"] as const;

export type Tab = (typeof TABS)[number];

type ReadStorage = Pick<Storage, "getItem">;
type WriteStorage = Pick<Storage, "setItem">;

export function parseTab(value: string | null | undefined): Tab {
  return value && (TABS as readonly string[]).includes(value)
    ? (value as Tab)
    : "downloads";
}

export function readStoredTab(storage: ReadStorage): Tab {
  return parseTab(storage.getItem(TAB_STORAGE_KEY));
}

export function persistTab(storage: WriteStorage, tab: Tab): void {
  storage.setItem(TAB_STORAGE_KEY, tab);
}
