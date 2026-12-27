import { getSettings, isPreset } from './settings';
import {
  isTikTokMediaUrl,
  isTikTokUrl,
  normalizeTikTokUrl,
} from './tiktok';

/** True for URLs the Zylra engine can fetch (`http`/`https` only). */
export function isDownloadableUrl(url: string | undefined): url is string {
  return !!url && /^https?:\/\//i.test(url);
}

export interface ContextTarget {
  linkUrl?: string;
  frameUrl?: string;
  pageUrl?: string;
  srcUrl?: string;
}

/**
 * Picks what a context-menu click should send to the app.
 *
 * A right-click on a video/audio element reports a `srcUrl`; on streaming
 * sites that URL is a media segment or a preview file, not the video the user
 * is watching. Sending it downloads only a fragment. Prefer an explicit link,
 * then the frame's page, then the top-level page; use `srcUrl` only when the
 * browser gave us no page at all.
 */
export function pickUrl(info: ContextTarget): string | null {
  const frame =
    info.frameUrl && info.frameUrl !== info.pageUrl ? info.frameUrl : undefined;
  const candidates = [info.linkUrl, frame, info.pageUrl, info.srcUrl].filter(
    isDownloadableUrl,
  );
  const first = candidates[0];
  if (!first) return null;
  // On TikTok a click can land on a profile/feed link while the active video
  // (or a media link in the same context) is what the user wants to save.
  if (isTikTokUrl(first) && !isTikTokMediaUrl(first)) {
    const media = candidates.find((candidate) => isTikTokMediaUrl(candidate));
    const chosen = media ?? first;
    return normalizeTikTokUrl(chosen) ?? chosen;
  }
  return normalizeTikTokUrl(first) ?? first;
}

export type ChoiceValue = string | undefined | null;

export interface DownloadChoice {
  preset: string;
  formatId?: string;
  audioFormatId?: string;
}

/**
 * Maps the popup's two controls onto the enqueue request.
 *
 * `quality` is `auto`, a preset (including `audio_mp3` / `audio_flac`) or an
 * explicit adaptive video format id. `audio` is `auto` or an explicit audio
 * stream id; it is sent alongside either a video choice or an audio-only
 * preset so the backend can pair/extract that exact stream.
 */
export function resolveChoice(
  quality: ChoiceValue,
  audio: ChoiceValue,
  defaultPreset: string,
): DownloadChoice {
  const chosen = (quality ?? 'auto').trim();
  const audioFormatId =
    audio && audio.trim() && audio.trim() !== 'auto' ? audio.trim() : undefined;
  let preset = defaultPreset || 'best';
  let formatId: string | undefined;
  if (chosen === 'auto' || chosen === '') {
    preset = defaultPreset || 'best';
  } else if (isPreset(chosen) || chosen === 'audio') {
    preset = chosen === 'audio' ? 'audio_mp3' : chosen;
  } else {
    preset = 'best';
    formatId = chosen;
  }
  return { preset, formatId, audioFormatId };
}

/** Reads the saved default preset without failing when storage is missing. */
export async function defaultPreset(): Promise<string> {
  try {
    return (await getSettings()).defaultPreset;
  } catch {
    return 'best';
  }
}
