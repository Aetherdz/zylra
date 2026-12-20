import { browser } from 'wxt/browser';

/** Canonical presets accepted by the Zylra engine (`validate_preset`). */
export type Preset = 'best' | '1080p' | '720p' | 'audio_mp3' | 'audio_flac';
export type PlaylistChoice = 'item' | 'all';
export type ExtensionLanguage = 'en' | 'ar' | 'ru' | 'zh-CN' | 'fr' | 'hi';

export interface Settings {
  defaultPreset: Preset;
  defaultPlaylist: PlaylistChoice;
  notifyOnComplete: boolean;
  language: 'auto' | ExtensionLanguage;
}

export const DEFAULTS: Settings = {
  defaultPreset: 'best',
  defaultPlaylist: 'item',
  notifyOnComplete: true,
  language: 'auto',
};

export const PRESET_OPTIONS: { value: Preset; labelKey: string }[] = [
  { value: 'best', labelKey: 'best' },
  { value: '1080p', labelKey: 'preset1080' },
  { value: '720p', labelKey: 'preset720' },
  { value: 'audio_mp3', labelKey: 'audioMp3' },
  { value: 'audio_flac', labelKey: 'audioFlac' },
];

export function isPreset(value: string): value is Preset {
  return PRESET_OPTIONS.some((option) => option.value === value);
}

const KEY = 'settings';

export async function getSettings(): Promise<Settings> {
  try {
    const stored = await browser.storage.local.get(KEY);
    const value = stored?.[KEY] as Partial<Settings> | undefined;
    return { ...DEFAULTS, ...(value ?? {}) };
  } catch {
    return { ...DEFAULTS };
  }
}

export async function saveSettings(patch: Partial<Settings>): Promise<Settings> {
  const next = { ...(await getSettings()), ...patch };
  await browser.storage.local.set({ [KEY]: next });
  return next;
}
