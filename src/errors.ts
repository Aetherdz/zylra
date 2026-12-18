import { en, type TFunction, type TranslationKey } from "./i18n";

/**
 * Backend errors use a stable `code: detail` shape (see
 * `src-tauri/src/errors.rs`). The UI translates the code for the active
 * language and keeps the detail for tooltips and logs.
 */
const CODE_RE = /^([a-z][a-z0-9_]*(?:\.[a-z0-9_]+)+):\s*([\s\S]*)$/;

export interface ParsedError {
  code: string;
  detail: string;
}

function rawText(error: unknown): string {
  if (typeof error === "string") return error;
  if (error instanceof Error) return error.message;
  if (error == null) return "";
  return String(error);
}

export function parseError(error: unknown): ParsedError {
  const text = rawText(error).trim();
  const match = CODE_RE.exec(text);
  if (!match) return { code: "", detail: text };
  return { code: match[1], detail: match[2].trim() };
}

function translatedCode(t: TFunction, code: string): string | null {
  const key = `error.${code}` as TranslationKey;
  if (Object.prototype.hasOwnProperty.call(en, key)) {
    return t(key);
  }
  return null;
}

/** Translates a code + detail pair coming from separate backend fields. */
export function errorFromParts(
  t: TFunction,
  code: string | null | undefined,
  detail: string | null | undefined,
  fallback?: string,
): string {
  const cleanCode = (code ?? "").trim();
  const cleanDetail = (detail ?? "").trim();
  if (cleanCode) {
    const translated = translatedCode(t, cleanCode);
    if (translated) return translated;
    if (cleanDetail) return errorMessage(t, cleanDetail, fallback);
  }
  if (cleanDetail) return errorMessage(t, cleanDetail, fallback);
  return fallback ?? t("error.error.generic");
}

/** Translates a tagged backend error or falls back to its readable detail. */
export function errorMessage(t: TFunction, error: unknown, fallback?: string): string {
  const raw = rawText(error).trim();
  if (!raw) return fallback ?? t("error.error.generic");
  const { code, detail } = parseError(raw);
  if (code) {
    const translated = translatedCode(t, code);
    if (translated) return translated;
    if (detail) return detail;
    return fallback ?? t("error.error.generic");
  }
  return detail || fallback || t("error.error.generic");
}

/** Detail text safe for a tooltip, even when the visible label is translated. */
export function errorDetail(t: TFunction, error: unknown): string {
  const raw = rawText(error).trim();
  if (!raw) return "";
  const { code, detail } = parseError(raw);
  if (code) {
    if (detail) return detail;
    return translatedCode(t, code) ?? raw;
  }
  return raw;
}
