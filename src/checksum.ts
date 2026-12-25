import type { TranslationKey } from "./i18n";
import type { ChecksumAlgorithm } from "./types";

export type ChecksumHint = { valid: boolean; key: TranslationKey };

/** Infers the digest algorithm from its hex length; `auto` is never inferred. */
export function inferChecksumAlgorithm(
  digest: string,
): Exclude<ChecksumAlgorithm, "auto"> | null {
  const length = digest.trim().length;
  if (length === 64) return "sha256";
  if (length === 40) return "sha1";
  if (length === 32) return "md5";
  return null;
}

/** Client-side format feedback for the expected-checksum field. */
export function validateChecksumInput(
  value: string,
  algorithm: ChecksumAlgorithm,
): ChecksumHint {
  const raw = value.trim();
  if (!raw) return { valid: true, key: "checksumFormatHint" };
  if (!/^[0-9a-fA-F]+$/.test(raw)) {
    return { valid: false, key: "checksumInvalidHex" };
  }
  const inferred = inferChecksumAlgorithm(raw);
  if (!inferred) return { valid: false, key: "checksumInvalidLength" };
  if (algorithm !== "auto" && algorithm !== inferred) {
    return { valid: false, key: "checksumAlgorithmMismatch" };
  }
  return { valid: true, key: "checksumReady" };
}
