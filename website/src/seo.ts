import {
  HELP_META,
  LANGUAGES,
  LANGUAGE_HTML,
  META,
  copy as COPY,
  directionFor,
  pagePath,
  type Lang,
  type Page,
} from "./i18n";
import type { HelpCopy, LocaleMeta } from "./locales/types";

/* Single source of truth for everything search engines and answer engines
   read: titles, descriptions, Open Graph, hreflang and JSON-LD. `seoHead`
   emits the tags for the prerendered HTML; `applyDocumentSeo` keeps the head
   in sync when the language is switched inside the single-page app. */

export const SITE_URL = "https://zylra.aether-dz.cv";
export const SITE_NAME = "Zylra";
export const REPO_URL = "https://github.com/Aetherdz/zylra";
/** Date the visible copy last changed; feeds WebPage.dateModified. */
export const SITE_UPDATED = "2026-12-30";

/** One 1200×630 share card per language, generated from each hero. */
export const OG_IMAGES: Record<Lang, string> = {
  en: `${SITE_URL}/og/en.png`,
  ar: `${SITE_URL}/og/ar.png`,
  ru: `${SITE_URL}/og/ru.png`,
  "zh-CN": `${SITE_URL}/og/zh.png`,
  fr: `${SITE_URL}/og/fr.png`,
  hi: `${SITE_URL}/og/hi.png`,
};

const SCREENSHOTS = [
  `${SITE_URL}/screenshots/zylra-downloads-dark.png`,
  `${SITE_URL}/screenshots/zylra-settings.png`,
  `${SITE_URL}/screenshots/zylra-history.png`,
];

const BASE = import.meta.env.BASE_URL;
const VERSION = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "";

function escapeAttr(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll('"', "&quot;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
}

/** Screenshot of the Zylra 0.6.0 "Not written" card shown on the help page. */
export const HELP_IMAGE = `${SITE_URL}/help/windows-not-written.jpg`;

export function canonicalFor(lang: Lang, page: Page = "home"): string {
  return `${SITE_URL}${pagePath(lang, page)}`;
}

/** Localized label, section lead and metadata for each secondary page. The
    copy already exists on the landing page, so every page gets its own title
    and description without a second translation pass. */
function pageMeta(lang: Lang, page: Page): LocaleMeta {
  if (page === "help") return HELP_META[lang];
  const base = META[lang];
  if (page === "home") return base;
  const t = COPY[lang];
  const info: Record<"features" | "extension" | "download" | "cli" | "faq", [string, string]> = {
    features: [t.navApp, `${t.benefitsTitle} ${t.surfacesLead}`],
    extension: [t.navExtension, t.extLead],
    download: [t.navDownload, t.dlLead],
    cli: [t.navCli, t.cliLead],
    faq: [t.navQuestions, t.faqLead],
  };
  const [label, lead] = info[page];
  return {
    title: `${label} — ${SITE_NAME}`,
    description: lead,
    ogAlt: `${label} — Zylra`,
    ogLocale: base.ogLocale,
    keywords: base.keywords,
  };
}

function metaFor(lang: Lang, page: Page): LocaleMeta {
  return pageMeta(lang, page);
}

function xDefaultFor(page: Page): string {
  return `${SITE_URL}${pagePath("en", page)}`;
}

/** JSON-LD graph: Organization, WebSite, WebPage, SoftwareApplication,
    BreadcrumbList on secondary pages and FAQPage on the questions page. The
    WebSite entity is shared across languages; the WebPage, app description
    and FAQ are localized per prerendered page. */
export function buildJsonLd(
  lang: Lang,
  t: Record<string, string>,
  page: Page = "home",
): Record<string, unknown> {
  const meta = pageMeta(lang, page);
  const canonical = canonicalFor(lang, page);
  const ogImage = OG_IMAGES[lang];
  const faqs =
    page === "faq"
      ? [1, 2, 3, 4, 5, 6, 7, 8]
          .map((index) => ({
            "@type": "Question",
            name: t[`faq${index}Q`],
            acceptedAnswer: { "@type": "Answer", text: t[`faq${index}A`] },
          }))
          .filter((entry) => Boolean(entry.name) && Boolean(entry.acceptedAnswer.text))
      : [];

  const webPage: Record<string, unknown> = {
    "@type": "WebPage",
    "@id": `${canonical}#webpage`,
    url: canonical,
    name: meta.title,
    description: meta.description,
    inLanguage: LANGUAGE_HTML[lang],
    isPartOf: { "@id": `${SITE_URL}/#website` },
    about: { "@id": `${SITE_URL}/#software` },
    primaryImageOfPage: {
      "@type": "ImageObject",
      url: ogImage,
      width: 1200,
      height: 630,
    },
    image: SCREENSHOTS,
    dateModified: SITE_UPDATED,
    publisher: { "@id": `${SITE_URL}/#organization` },
  };
  if (page !== "home") {
    webPage.breadcrumb = { "@id": `${canonical}#breadcrumb` };
  }

  const app: Record<string, unknown> = {
    "@type": "SoftwareApplication",
    "@id": `${SITE_URL}/#software`,
    name: SITE_NAME,
    alternateName: "Zylra download manager",
    url: `${SITE_URL}/`,
    description: meta.description,
    mainEntityOfPage: { "@id": `${canonical}#webpage` },
    applicationCategory: "UtilitiesApplication",
    applicationSubCategory: "Download manager",
    operatingSystem: "Windows, macOS, Linux",
    license: "https://opensource.org/licenses/MIT",
    isAccessibleForFree: true,
    offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
    downloadUrl: `${REPO_URL}/releases/latest`,
    installUrl: `${REPO_URL}/releases/latest`,
    codeRepository: REPO_URL,
    screenshot: SCREENSHOTS,
    featureList: [
      t.benefit1Title,
      t.benefit2Title,
      t.benefit3Title,
      t.benefit4Title,
    ].filter(Boolean),
    inLanguage: LANGUAGE_HTML[lang],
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
        alternateName: "Zylra download manager",
        description: meta.description,
        inLanguage: LANGUAGES.map((item) => LANGUAGE_HTML[item]),
        publisher: { "@id": `${SITE_URL}/#organization` },
      },
      webPage,
      app,
      ...(page !== "home"
        ? [
            {
              "@type": "BreadcrumbList",
              "@id": `${canonical}#breadcrumb`,
              itemListElement: [
                {
                  "@type": "ListItem",
                  position: 1,
                  name: SITE_NAME,
                  item: canonicalFor(lang, "home"),
                },
                {
                  "@type": "ListItem",
                  position: 2,
                  name: meta.title.replace(` — ${SITE_NAME}`, ""),
                  item: canonical,
                },
              ],
            },
          ]
        : []),
      ...(faqs.length > 0
        ? [
            {
              "@type": "FAQPage",
              "@id": `${canonical}#faq`,
              url: canonical,
              inLanguage: LANGUAGE_HTML[lang],
              isPartOf: { "@id": `${SITE_URL}/#website` },
              mainEntity: faqs,
            },
          ]
        : []),
    ],
  };
}

/** JSON-LD graph for the Windows help article: WebPage, breadcrumb, a
    TechArticle that answers the error query and a HowTo for the fix steps. */
export function buildHelpJsonLd(
  lang: Lang,
  t: HelpCopy,
  meta: LocaleMeta,
): Record<string, unknown> {
  const canonical = canonicalFor(lang, "help");
  const home = canonicalFor(lang, "home");
  const ogImage = OG_IMAGES[lang];
  const step = (index: 1 | 2 | 3 | 4 | 5) => ({
    "@type": "HowToStep",
    position: index,
    name: t[`step${index}Title`],
    text: t[`step${index}Body`],
    url: `${canonical}#help-step-${index}`,
  });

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
        alternateName: "Zylra download manager",
        inLanguage: LANGUAGES.map((item) => LANGUAGE_HTML[item]),
        publisher: { "@id": `${SITE_URL}/#organization` },
      },
      {
        /* Defined in this graph too: the WebPage and TechArticle below point
           `about` at #software, and an unresolved @id is a dangling reference. */
        "@type": "SoftwareApplication",
        "@id": `${SITE_URL}/#software`,
        name: SITE_NAME,
        alternateName: "Zylra download manager",
        url: `${SITE_URL}/`,
        applicationCategory: "UtilitiesApplication",
        applicationSubCategory: "Download manager",
        operatingSystem: "Windows, macOS, Linux",
        license: "https://opensource.org/licenses/MIT",
        isAccessibleForFree: true,
        offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
        downloadUrl: `${REPO_URL}/releases/latest`,
        codeRepository: REPO_URL,
        inLanguage: LANGUAGE_HTML[lang],
        publisher: { "@id": `${SITE_URL}/#organization` },
        ...(VERSION ? { softwareVersion: VERSION } : {}),
      },
      {
        "@type": "WebPage",
        "@id": `${canonical}#webpage`,
        url: canonical,
        name: meta.title,
        description: meta.description,
        inLanguage: LANGUAGE_HTML[lang],
        isPartOf: { "@id": `${SITE_URL}/#website` },
        about: { "@id": `${SITE_URL}/#software` },
        primaryImageOfPage: {
          "@type": "ImageObject",
          url: HELP_IMAGE,
          width: 403,
          height: 192,
        },
        image: [HELP_IMAGE, ogImage],
        dateModified: SITE_UPDATED,
        breadcrumb: { "@id": `${canonical}#breadcrumb` },
        publisher: { "@id": `${SITE_URL}/#organization` },
      },
      {
        "@type": "BreadcrumbList",
        "@id": `${canonical}#breadcrumb`,
        itemListElement: [
          {
            "@type": "ListItem",
            position: 1,
            name: t.crumbHome,
            item: home,
          },
          {
            "@type": "ListItem",
            position: 2,
            name: t.crumbExtension,
            item: canonicalFor(lang, "extension"),
          },
          {
            "@type": "ListItem",
            position: 3,
            name: t.crumbHelp,
            item: canonical,
          },
        ],
      },
      {
        "@type": "TechArticle",
        "@id": `${canonical}#article`,
        headline: t.title,
        description: meta.description,
        inLanguage: LANGUAGE_HTML[lang],
        dateModified: SITE_UPDATED,
        image: [HELP_IMAGE, ogImage],
        mainEntityOfPage: { "@id": `${canonical}#webpage` },
        author: { "@id": `${SITE_URL}/#organization` },
        publisher: { "@id": `${SITE_URL}/#organization` },
        about: { "@id": `${SITE_URL}/#software` },
        articleSection: "Extension",
      },
      {
        "@type": "HowTo",
        "@id": `${canonical}#how-to`,
        name: t.fixTitle,
        description: t.fixLead,
        inLanguage: LANGUAGE_HTML[lang],
        mainEntityOfPage: { "@id": `${canonical}#webpage` },
        step: [step(1), step(2), step(3), step(4), step(5)],
      },
    ],
  };
}

function jsonLdString(lang: Lang, t: Record<string, string>, page: Page = "home"): string {
  // U+003C is escaped so the payload can never close the script element.
  const graph =
    page === "help"
      ? buildHelpJsonLd(lang, t as unknown as HelpCopy, HELP_META[lang])
      : buildJsonLd(lang, t, page);
  return JSON.stringify(graph).replaceAll("<", "\\u003c");
}

/** All SEO-related head tags for one language and page, newline-free per tag. */
export function seoHead(lang: Lang, t: Record<string, string>, page: Page = "home"): string {
  const meta = metaFor(lang, page);
  const canonical = canonicalFor(lang, page);
  const ogImage = OG_IMAGES[lang];
  const alternates = [
    ...LANGUAGES.map(
      (item) =>
        `<link rel="alternate" hreflang="${LANGUAGE_HTML[item]}" href="${SITE_URL}${pagePath(item, page)}" />`,
    ),
    `<link rel="alternate" hreflang="x-default" href="${xDefaultFor(page)}" />`,
  ];
  const ogAlternates = LANGUAGES.filter((item) => item !== lang).map(
    (item) => `<meta property="og:locale:alternate" content="${META[item].ogLocale}" />`,
  );
  const tags = [
    `<title>${escapeAttr(meta.title)}</title>`,
    `<meta name="description" content="${escapeAttr(meta.description)}" />`,
    `<meta name="robots" content="index, follow, max-image-preview:large, max-snippet:-1, max-video-preview:-1" />`,
    `<meta name="keywords" content="${escapeAttr(meta.keywords)}" />`,
    `<meta name="author" content="Zylra contributors" />`,
    `<meta name="application-name" content="Zylra" />`,
    `<meta name="apple-mobile-web-app-title" content="Zylra" />`,
    `<link rel="canonical" href="${canonical}" />`,
    ...alternates,
    `<link rel="sitemap" type="application/xml" title="Sitemap" href="${SITE_URL}/sitemap.xml" />`,
    ...(page === "help"
      ? [`<meta property="article:modified_time" content="${SITE_UPDATED}" />`]
      : []),
    `<link rel="icon" href="${BASE}favicon.ico" sizes="any" />`,
    `<link rel="icon" href="${BASE}zylra-logo.svg" type="image/svg+xml" />`,
    `<link rel="icon" href="${BASE}favicon-32x32.png" type="image/png" sizes="32x32" />`,
    `<link rel="apple-touch-icon" href="${BASE}apple-touch-icon.png" sizes="180x180" />`,
    `<link rel="manifest" href="${BASE}manifest.webmanifest" />`,
    `<meta property="og:site_name" content="Zylra" />`,
    `<meta property="og:type" content="${page === "help" ? "article" : "website"}" />`,
    `<meta property="og:url" content="${canonical}" />`,
    `<meta property="og:title" content="${escapeAttr(meta.title)}" />`,
    `<meta property="og:description" content="${escapeAttr(meta.description)}" />`,
    `<meta property="og:locale" content="${meta.ogLocale}" />`,
    ...ogAlternates,
    `<meta property="og:image" content="${ogImage}" />`,
    `<meta property="og:image:type" content="image/png" />`,
    `<meta property="og:image:width" content="1200" />`,
    `<meta property="og:image:height" content="630" />`,
    `<meta property="og:image:alt" content="${escapeAttr(meta.ogAlt)}" />`,
    `<meta name="twitter:card" content="summary_large_image" />`,
    `<meta name="twitter:title" content="${escapeAttr(meta.title)}" />`,
    `<meta name="twitter:description" content="${escapeAttr(meta.description)}" />`,
    `<meta name="twitter:image" content="${ogImage}" />`,
    `<meta name="twitter:image:alt" content="${escapeAttr(meta.ogAlt)}" />`,
    `<script type="application/ld+json" data-seo-ld="true">${jsonLdString(lang, t, page)}</script>`,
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

function syncAlternateLinks(page: Page): void {
  document.head
    .querySelectorAll<HTMLLinkElement>('link[rel="alternate"][hreflang]')
    .forEach((node) => node.remove());
  const fragment = document.createDocumentFragment();
  const entries: Array<[string, string]> = [
    ...LANGUAGES.map((item): [string, string] => [
      LANGUAGE_HTML[item],
      `${SITE_URL}${pagePath(item, page)}`,
    ]),
    ["x-default", xDefaultFor(page)],
  ];
  for (const [hreflang, href] of entries) {
    const link = document.createElement("link");
    link.rel = "alternate";
    link.hreflang = hreflang;
    link.href = href;
    fragment.appendChild(link);
  }
  const anchor = document.head.querySelector<HTMLLinkElement>('link[rel="canonical"]');
  if (anchor) anchor.after(fragment);
  else document.head.appendChild(fragment);
}

function syncOgLocaleAlternates(lang: Lang): void {
  document.head
    .querySelectorAll('meta[property="og:locale:alternate"]')
    .forEach((node) => node.remove());
  for (const item of LANGUAGES) {
    if (item === lang) continue;
    const element = document.createElement("meta");
    element.setAttribute("property", "og:locale:alternate");
    element.setAttribute("content", META[item].ogLocale);
    document.head.appendChild(element);
  }
}

/** Keeps document.title, description, canonical, Open Graph and JSON-LD in
    sync with the active language when the visitor switches it in the app. */
export function applyDocumentSeo(
  lang: Lang,
  t: Record<string, string>,
  page: Page = "home",
): void {
  if (typeof document === "undefined") return;
  const meta = metaFor(lang, page);
  const canonical = canonicalFor(lang, page);
  const ogImage = OG_IMAGES[lang];
  document.title = meta.title;
  upsertMeta("name", "description", meta.description);
  upsertMeta("name", "keywords", meta.keywords);
  upsertMeta("property", "og:type", page === "help" ? "article" : "website");
  upsertMeta("property", "og:url", canonical);
  upsertMeta("property", "og:title", meta.title);
  upsertMeta("property", "og:description", meta.description);
  upsertMeta("property", "og:locale", meta.ogLocale);
  upsertMeta("property", "og:image", ogImage);
  upsertMeta("property", "og:image:alt", meta.ogAlt);
  upsertMeta("name", "twitter:title", meta.title);
  upsertMeta("name", "twitter:description", meta.description);
  upsertMeta("name", "twitter:image", ogImage);
  upsertMeta("name", "twitter:image:alt", meta.ogAlt);
  syncOgLocaleAlternates(lang);
  let link = document.head.querySelector<HTMLLinkElement>('link[rel="canonical"]');
  if (!link) {
    link = document.createElement("link");
    link.rel = "canonical";
    document.head.appendChild(link);
  }
  link.href = canonical;
  syncAlternateLinks(page);
  const ld = document.head.querySelector('script[data-seo-ld]');
  if (ld) ld.textContent = jsonLdString(lang, t, page);
  document.documentElement.lang = LANGUAGE_HTML[lang];
  document.documentElement.dir = directionFor(lang);
}
