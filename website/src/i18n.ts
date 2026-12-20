/* The six languages the Zylra site ships in. URL paths are English at the
   root, and a short prefix for every other language; hreflang and <html lang>
   use the full BCP 47 tag (zh-CN). */
import { en, enTicker, enCompare, enMeta, type Copy } from "./locales/en";
import { ar, arTicker, arCompare, arMeta } from "./locales/ar";
import { ru, ruTicker, ruCompare, ruMeta } from "./locales/ru";
import { zhCN, zhCNTicker, zhCNCompare, zhCNMeta } from "./locales/zh-CN";
import { fr, frTicker, frCompare, frMeta } from "./locales/fr";
import { hi, hiTicker, hiCompare, hiMeta } from "./locales/hi";
import type { LocaleMeta } from "./locales/types";

export type { Copy };
export type Lang = "en" | "ar" | "ru" | "zh-CN" | "fr" | "hi";

export const LANGUAGES: Lang[] = ["en", "ar", "ru", "zh-CN", "fr", "hi"];

export const LANGUAGE_NATIVE: Record<Lang, string> = {
  en: "English",
  ar: "العربية",
  ru: "Русский",
  "zh-CN": "简体中文",
  fr: "Français",
  hi: "हिन्दी",
};

export const LANGUAGE_SHORT: Record<Lang, string> = {
  en: "EN",
  ar: "AR",
  ru: "RU",
  "zh-CN": "ZH",
  fr: "FR",
  hi: "HI",
};

/** BCP 47 tag for <html lang>, hreflang and JSON-LD. */
export const LANGUAGE_HTML: Record<Lang, string> = {
  en: "en",
  ar: "ar",
  ru: "ru",
  "zh-CN": "zh-CN",
  fr: "fr",
  hi: "hi",
};

/** URL path of each language's prerendered page. */
export const LANGUAGE_PATH: Record<Lang, string> = {
  en: "/",
  ar: "/ar/",
  ru: "/ru/",
  "zh-CN": "/zh/",
  fr: "/fr/",
  hi: "/hi/",
};

export function directionFor(lang: Lang): "rtl" | "ltr" {
  return lang === "ar" ? "rtl" : "ltr";
}

export const copy: Record<Lang, Copy> = {
  en,
  ar,
  ru,
  "zh-CN": zhCN,
  fr,
  hi,
};

export const TICKER: Record<Lang, string[]> = {
  en: enTicker,
  ar: arTicker,
  ru: ruTicker,
  "zh-CN": zhCNTicker,
  fr: frTicker,
  hi: hiTicker,
};

export const COMPARE: Record<Lang, Array<[string, string, string]>> = {
  en: enCompare,
  ar: arCompare,
  ru: ruCompare,
  "zh-CN": zhCNCompare,
  fr: frCompare,
  hi: hiCompare,
};

export const META: Record<Lang, LocaleMeta> = {
  en: enMeta,
  ar: arMeta,
  ru: ruMeta,
  "zh-CN": zhCNMeta,
  fr: frMeta,
  hi: hiMeta,
};

/** Accepts a ?lang= value such as "ar", "zh", "zh-cn" or "zh-CN". */
export function parseLang(value: string | null | undefined): Lang | null {
  if (!value) return null;
  switch (value.trim().toLowerCase()) {
    case "en":
    case "en-us":
    case "en-gb":
      return "en";
    case "ar":
      return "ar";
    case "ru":
      return "ru";
    case "zh":
    case "zh-cn":
    case "zh-hans":
    case "cn":
      return "zh-CN";
    case "fr":
      return "fr";
    case "hi":
      return "hi";
    default:
      return null;
  }
}

/** Derives the language from a pathname such as /ar/ or /zylra/zh/. */
export function langFromPath(pathname: string): Lang | null {
  const match = /\/(ar|ru|zh|fr|hi)\/?$/.exec(pathname);
  if (!match) return null;
  switch (match[1]) {
    case "ar":
      return "ar";
    case "ru":
      return "ru";
    case "zh":
      return "zh-CN";
    case "fr":
      return "fr";
    case "hi":
      return "hi";
    default:
      return null;
  }
}

/** Swaps the language prefix of a pathname while keeping any host base
    prefix (e.g. /zylra/ on GitHub Pages) and deeper paths intact. */
export function pathWithLang(pathname: string, lang: Lang): string {
  let base = pathname.replace(/\/(ar|ru|zh|fr|hi)\/?$/, "/");
  if (!base.endsWith("/")) base = `${base}/`;
  if (lang === "en") return base;
  return `${base}${LANGUAGE_PATH[lang].replaceAll("/", "")}/`;
}
