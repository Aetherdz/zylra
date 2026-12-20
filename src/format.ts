import type { Language } from "./types";

const DATE_LOCALES: Record<Language, string> = {
  en: "en-US",
  ar: "ar-EG",
  ru: "ru-RU",
  "zh-CN": "zh-CN",
  fr: "fr-FR",
  hi: "hi-IN",
};

export function formatDate(unixSeconds: number, language: Language): string {
  if (!unixSeconds) return "—";
  const locale = DATE_LOCALES[language] ?? "en-US";
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(unixSeconds * 1000));
}

export function formatPercent(value: number): string {
  const safe = Number.isFinite(value) ? Math.max(0, Math.min(100, value)) : 0;
  return `${safe.toFixed(1)}%`;
}

export function formatBytes(bytes: number): string {
  if (!Number.isFinite(bytes) || bytes <= 0) return "0 B";
  const units = ["B", "KB", "MB", "GB", "TB"];
  let value = bytes;
  let unit = 0;
  while (value >= 1024 && unit < units.length - 1) {
    value /= 1024;
    unit += 1;
  }
  const digits = value >= 100 || unit === 0 ? 0 : value >= 10 ? 1 : 2;
  return `${value.toFixed(digits)} ${units[unit]}`;
}

export function formatSpeed(bps: number): string {
  if (!Number.isFinite(bps) || bps <= 0) return "0 B/s";
  return `${formatBytes(bps)}/s`;
}

export function formatPercentOf(done: number, total: number): number {
  if (!total) return 0;
  return Math.max(0, Math.min(100, (done / total) * 100));
}

export function truncateMiddle(value: string, head = 28, tail = 14): string {
  if (value.length <= head + tail + 3) return value;
  return `${value.slice(0, head)}…${value.slice(-tail)}`;
}
