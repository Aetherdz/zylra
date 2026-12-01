import type { Language } from "./types";

export function formatDate(unixSeconds: number, language: Language): string {
  if (!unixSeconds) return "—";
  const locale = language === "ar" ? "ar-EG" : "en-US";
  return new Intl.DateTimeFormat(locale, {
    dateStyle: "medium",
    timeStyle: "short",
  }).format(new Date(unixSeconds * 1000));
}

export function formatPercent(value: number): string {
  const safe = Number.isFinite(value) ? Math.max(0, Math.min(100, value)) : 0;
  return `${safe.toFixed(1)}%`;
}
