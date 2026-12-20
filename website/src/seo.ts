import type { Lang } from "./App";

/* Single source of truth for everything search engines and answer engines
   read: titles, descriptions, Open Graph, hreflang and JSON-LD. `seoHead`
   emits the tags for the prerendered HTML; `applyDocumentSeo` keeps the head
   in sync when the language is switched inside the single-page app. */

export const SITE_URL = "https://zylra.aether-dz.cv";
export const SITE_NAME = "Zylra";
export const REPO_URL = "https://github.com/Aetherdz/zylra";
export const OG_IMAGE = `${SITE_URL}/readme/social.png`;

const BASE = import.meta.env.BASE_URL;
const VERSION = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "";

interface MetaCopy {
  title: string;
  description: string;
  ogAlt: string;
  ogLocale: string;
  keywords: string;
}

const META: Record<Lang, MetaCopy> = {
  en: {
    title: "Zylra — Fast, private download manager for Windows, Linux & macOS",
    description:
      "Free, open-source download manager for Windows, Linux and macOS. Up to 16 connections per file, resume after a restart, yt-dlp video, and a Chrome & Firefox extension. No account, no telemetry.",
    ogAlt: "Zylra — a fast, private download manager for Windows, Linux and macOS",
    ogLocale: "en_US",
    keywords:
      "Zylra, download manager, download accelerator, yt-dlp GUI, video downloader, Chrome extension, Firefox extension, Windows download manager, Linux download manager, macOS download manager, open source",
  },
  ar: {
    title: "زيلرا Zylra — مدير تنزيلات سريع وخاص لويندوز ولينكس وماك",
    description:
      "مدير تنزيلات مجاني ومفتوح المصدر لويندوز ولينكس وماك. حتى 16 اتصالًا لكل ملف، استكمال بعد إعادة التشغيل، تنزيل فيديو عبر yt-dlp، وإضافة لكروم وفايرفوكس. بلا حساب ولا تتبّع.",
    ogAlt: "زيلرا — مدير تنزيلات سريع وخاص لويندوز ولينكس وماك",
    ogLocale: "ar_AR",
    keywords:
      "زيلرا, Zylra, مدير تنزيلات, برنامج تحميل, تسريع التحميل, تحميل فيديو, yt-dlp, إضافة كروم, إضافة فايرفوكس, ويندوز, لينكس, ماك, مفتوح المصدر",
  },
};

function escapeAttr(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll('"', "&quot;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
}

export function canonicalFor(lang: Lang): string {
  return lang === "ar" ? `${SITE_URL}/ar/` : `${SITE_URL}/`;
}

/** JSON-LD graph: Organization, WebSite, SoftwareApplication and FAQPage. */
export function buildJsonLd(lang: Lang, t: Record<string, string>): Record<string, unknown> {
  const meta = META[lang];
  const faqs = [1, 2, 3, 4, 5, 6, 7, 8]
    .map((index) => ({
      "@type": "Question",
      name: t[`faq${index}Q`],
      acceptedAnswer: { "@type": "Answer", text: t[`faq${index}A`] },
    }))
    .filter((entry) => Boolean(entry.name) && Boolean(entry.acceptedAnswer.text));

  const app: Record<string, unknown> = {
    "@type": "SoftwareApplication",
    "@id": `${SITE_URL}/#software`,
    name: SITE_NAME,
    url: `${SITE_URL}/`,
    description: meta.description,
    applicationCategory: "UtilitiesApplication",
    applicationSubCategory: "Download manager",
    operatingSystem: "Windows, macOS, Linux",
    license: "https://opensource.org/licenses/MIT",
    isAccessibleForFree: true,
    offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
    downloadUrl: `${REPO_URL}/releases/latest`,
    codeRepository: REPO_URL,
    screenshot: [
      `${SITE_URL}/screenshots/zylra-downloads-dark.png`,
      `${SITE_URL}/screenshots/zylra-settings.png`,
      `${SITE_URL}/screenshots/zylra-history.png`,
    ],
    featureList: [
      t.benefit1Title,
      t.benefit2Title,
      t.benefit3Title,
      t.benefit4Title,
    ].filter(Boolean),
    inLanguage: lang,
    publisher: { "@id": `${SITE_URL}/#organization` },
  };
  if (VERSION) app.softwareVersion = VERSION;

  return {
    "@context": "https://schema.org",
    "@graph": [
      {
        "@type": "Organization",
        "@id": `${SITE_URL}/#organization`,
        name: SITE_NAME,
        url: `${SITE_URL}/`,
        logo: {
          "@type": "ImageObject",
          url: `${SITE_URL}/zylra-icon-512.png`,
          width: 512,
          height: 512,
        },
        sameAs: [REPO_URL],
      },
      {
        "@type": "WebSite",
        "@id": `${SITE_URL}/#website`,
        url: `${SITE_URL}/`,
        name: SITE_NAME,
        description: meta.description,
        inLanguage: ["en", "ar"],
        publisher: { "@id": `${SITE_URL}/#organization` },
      },
      app,
      ...(faqs.length > 0
        ? [
            {
              "@type": "FAQPage",
              "@id": `${SITE_URL}/#faq`,
              inLanguage: lang,
              mainEntity: faqs,
            },
          ]
        : []),
    ],
  };
}

function jsonLdString(lang: Lang, t: Record<string, string>): string {
  // U+003C is escaped so the payload can never close the script element.
  return JSON.stringify(buildJsonLd(lang, t)).replaceAll("<", "\\u003c");
}

/** All SEO-related head tags for one language, newline-free per tag. */
export function seoHead(lang: Lang, t: Record<string, string>): string {
  const meta = META[lang];
  const alternate = META[lang === "en" ? "ar" : "en"];
  const canonical = canonicalFor(lang);
  const tags = [
    `<title>${escapeAttr(meta.title)}</title>`,
    `<meta name="description" content="${escapeAttr(meta.description)}" />`,
    `<meta name="robots" content="index, follow, max-image-preview:large, max-snippet:-1, max-video-preview:-1" />`,
    `<meta name="keywords" content="${escapeAttr(meta.keywords)}" />`,
    `<meta name="author" content="Zylra contributors" />`,
    `<meta name="application-name" content="Zylra" />`,
    `<meta name="apple-mobile-web-app-title" content="Zylra" />`,
    `<link rel="canonical" href="${canonical}" />`,
    `<link rel="alternate" hreflang="en" href="${SITE_URL}/" />`,
    `<link rel="alternate" hreflang="ar" href="${SITE_URL}/ar/" />`,
    `<link rel="alternate" hreflang="x-default" href="${SITE_URL}/" />`,
    `<link rel="icon" href="${BASE}favicon.ico" sizes="any" />`,
    `<link rel="icon" href="${BASE}zylra-logo.svg" type="image/svg+xml" />`,
    `<link rel="icon" href="${BASE}favicon-32x32.png" type="image/png" sizes="32x32" />`,
    `<link rel="apple-touch-icon" href="${BASE}apple-touch-icon.png" sizes="180x180" />`,
    `<link rel="manifest" href="${BASE}manifest.webmanifest" />`,
    `<meta property="og:site_name" content="Zylra" />`,
    `<meta property="og:type" content="website" />`,
    `<meta property="og:url" content="${canonical}" />`,
    `<meta property="og:title" content="${escapeAttr(meta.title)}" />`,
    `<meta property="og:description" content="${escapeAttr(meta.description)}" />`,
    `<meta property="og:locale" content="${meta.ogLocale}" />`,
    `<meta property="og:locale:alternate" content="${alternate.ogLocale}" />`,
    `<meta property="og:image" content="${OG_IMAGE}" />`,
    `<meta property="og:image:type" content="image/png" />`,
    `<meta property="og:image:width" content="1200" />`,
    `<meta property="og:image:height" content="630" />`,
    `<meta property="og:image:alt" content="${escapeAttr(meta.ogAlt)}" />`,
    `<meta name="twitter:card" content="summary_large_image" />`,
    `<meta name="twitter:title" content="${escapeAttr(meta.title)}" />`,
    `<meta name="twitter:description" content="${escapeAttr(meta.description)}" />`,
    `<meta name="twitter:image" content="${OG_IMAGE}" />`,
    `<meta name="twitter:image:alt" content="${escapeAttr(meta.ogAlt)}" />`,
    `<script type="application/ld+json" data-seo-ld="true">${jsonLdString(lang, t)}</script>`,
  ];
  return tags.join("\n    ");
}

function upsertMeta(attribute: "name" | "property", key: string, content: string): void {
  let element = document.head.querySelector<HTMLMetaElement>(`meta[${attribute}="${key}"]`);
  if (!element) {
    element = document.createElement("meta");
    element.setAttribute(attribute, key);
    document.head.appendChild(element);
  }
  element.setAttribute("content", content);
}

/** Keeps document.title, description, canonical, Open Graph and JSON-LD in
    sync with the active language when the visitor switches it in the app. */
export function applyDocumentSeo(lang: Lang, t: Record<string, string>): void {
  if (typeof document === "undefined") return;
  const meta = META[lang];
  const alternate = META[lang === "en" ? "ar" : "en"];
  const canonical = canonicalFor(lang);
  document.title = meta.title;
  upsertMeta("name", "description", meta.description);
  upsertMeta("name", "keywords", meta.keywords);
  upsertMeta("property", "og:url", canonical);
  upsertMeta("property", "og:title", meta.title);
  upsertMeta("property", "og:description", meta.description);
  upsertMeta("property", "og:locale", meta.ogLocale);
  upsertMeta("property", "og:locale:alternate", alternate.ogLocale);
  upsertMeta("name", "twitter:title", meta.title);
  upsertMeta("name", "twitter:description", meta.description);
  let link = document.head.querySelector<HTMLLinkElement>('link[rel="canonical"]');
  if (!link) {
    link = document.createElement("link");
    link.rel = "canonical";
    document.head.appendChild(link);
  }
  link.href = canonical;
  const ld = document.head.querySelector('script[data-seo-ld]');
  if (ld) ld.textContent = jsonLdString(lang, t);
  document.documentElement.lang = lang;
  document.documentElement.dir = lang === "ar" ? "rtl" : "ltr";
}
