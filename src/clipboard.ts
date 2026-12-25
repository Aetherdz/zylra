/**
 * Clipboard watching helpers.
 *
 * The watcher only reacts to a single http(s) URL copied after watching was
 * enabled. The first read after enabling records a baseline so whatever was
 * already on the clipboard does not pop a notification, and unchanged text is
 * ignored until the clipboard changes.
 */

export const MAX_CLIPBOARD_URL_LENGTH = 8192;

/** A pasted or copied block counts as one URL only when it is exactly one
 * valid http(s) URL without credentials, whitespace or extra lines. */
export function singleHttpUrl(text: string): string | null {
  const trimmed = text.trim();
  if (!trimmed || trimmed.length > MAX_CLIPBOARD_URL_LENGTH || /\s/.test(trimmed)) {
    return null;
  }
  try {
    const url = new URL(trimmed);
    if (url.protocol !== "http:" && url.protocol !== "https:") return null;
    if (!url.hostname) return null;
    if (url.username || url.password) return null;
    return trimmed;
  } catch {
    return null;
  }
}

/**
 * Decides whether a clipboard read should offer a URL to the user.
 *
 * `previousText` is the last text observed by the watch session, or `null`
 * before the first read (the baseline read). Returns the trimmed candidate URL
 * or `null`; it never approves a download on its own.
 */
export function clipboardCandidate(
  previousText: string | null,
  currentText: string,
  watchEnabled: boolean,
): string | null {
  if (!watchEnabled) return null;
  if (previousText === null) return null;
  if (currentText === previousText) return null;
  return singleHttpUrl(currentText);
}
