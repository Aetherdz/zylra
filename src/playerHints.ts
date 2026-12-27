/**
 * Splits the localized keyboard hint bar into its individual chips and drops
 * the fullscreen shortcut for audio-only playback, where that key is a no-op.
 */
export function splitPlayerHints(hint: string, isAudio: boolean): string[] {
  return hint
    .split("·")
    .map((part) => part.trim())
    .filter(Boolean)
    .filter((part) => !isAudio || !/^F(?:\s|$)/.test(part));
}
