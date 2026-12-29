/* The six languages the Zylra site ships in. URL paths are English at the
   root, and a short prefix for every other language; hreflang and <html lang>
   use the full BCP 47 tag (zh-CN). */
import {
  en,
  enTicker,
  enCompare,
  enMeta,
  enHelp,
  enHelpMeta,
  type Copy,
} from "./locales/en";
import { ar, arTicker, arCompare, arMeta, arHelp, arHelpMeta } from "./locales/ar";
import { ru, ruTicker, ruCompare, ruMeta, ruHelp, ruHelpMeta } from "./locales/ru";
import {
  zhCN,
  zhCNTicker,
  zhCNCompare,
  zhCNMeta,
  zhCNHelp,
  zhCNHelpMeta,
} from "./locales/zh-CN";
import { fr, frTicker, frCompare, frMeta, frHelp, frHelpMeta } from "./locales/fr";
import { hi, hiTicker, hiCompare, hiMeta, hiHelp, hiHelpMeta } from "./locales/hi";
import type { HelpCopy, LocaleMeta } from "./locales/types";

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

/** Every prerendered page kind. `home` sits at the language root; every other
    page gets its own slug under the language prefix (en: /features/, ar:
    /ar/features/). Each page is its own URL, title, canonical and hreflang
    set, so the site reads as short pages instead of one long document. */
export const PAGE_SLUGS = {
  home: "",
  features: "features",
  extension: "browser-extension",
  download: "download",
  cli: "command-line",
  faq: "faq",
  help: "windows-extension-help",
} as const;

export type Page = keyof typeof PAGE_SLUGS;

/** Slug of the Windows extension help article under each language. */
export const HELP_SLUG = PAGE_SLUGS.help;

/** Canonical path of a page in one language. */
export function pagePath(lang: Lang, page: Page): string {
  const slug = PAGE_SLUGS[page];
  return slug ? `${LANGUAGE_PATH[lang]}${slug}/` : LANGUAGE_PATH[lang];
}

/** URL path of the help article in each language. */
export const HELP_PATH = Object.fromEntries(
  LANGUAGES.map((lang) => [lang, pagePath(lang, "help")]),
) as Record<Lang, string>;

/** Which page a pathname names. Unknown paths render the landing page. */
export function pageFromPath(pathname: string): Page {
  const entries = Object.entries(PAGE_SLUGS) as Array<[Page, string]>;
  for (const [page, slug] of entries) {
    if (slug && new RegExp(`/${slug}/?$`).test(pathname)) return page;
  }
  return "home";
}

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

export const HELP_COPY: Record<Lang, HelpCopy> = {
  en: enHelp,
  ar: arHelp,
  ru: ruHelp,
  "zh-CN": zhCNHelp,
  fr: frHelp,
  hi: hiHelp,
};

export const HELP_META: Record<Lang, LocaleMeta> = {
  en: enHelpMeta,
  ar: arHelpMeta,
  ru: ruHelpMeta,
  "zh-CN": zhCNHelpMeta,
  fr: frHelpMeta,
  hi: hiHelpMeta,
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

/** Derives the language from a pathname such as /ar/, /zylra/zh/ or
    /ar/windows-extension-help/. */
export function langFromPath(pathname: string): Lang | null {
  const match = /\/(ar|ru|zh|fr|hi)(?=\/|$)/.exec(pathname);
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
    prefix (e.g. /zylra/ on GitHub Pages) and the page slug intact. */
export function pathWithLang(pathname: string, lang: Lang): string {
  const page = pageFromPath(pathname);
  let host = pathname.replace(/\/(ar|ru|zh|fr|hi)(?=\/|$)/, "");
  const slug = PAGE_SLUGS[page];
  if (slug) host = host.replace(new RegExp(`/${slug}/?$`), "/");
  if (!host.endsWith("/")) host = `${host}/`;
  return `${host}${pagePath(lang, page).slice(1)}`;
}
