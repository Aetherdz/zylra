/* SEO metadata for the documentation pages under /docs/. Kept apart from
   seo.ts so the marketing pages never bundle the docs JSON: only DocsPage and
   the build-time renderer import this module. */
import {
  OG_IMAGES,
  REPO_URL,
  SITE_NAME,
  SITE_UPDATED,
  SITE_URL,
} from "./seo";
import docsData from "./docs.generated.json";

const VERSION = typeof __APP_VERSION__ === "string" ? __APP_VERSION__ : "";

function escapeAttr(value: string): string {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll('"', "&quot;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;");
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

const BASE = import.meta.env.BASE_URL;

export interface DocMeta {
  slug: string;
  file: string;
  group: string;
  label: string;
  title: string;
  summary: string;
}

interface DocsData {
  groups: Array<{ id: string; title: string }>;
  docs: DocMeta[];
}

const DOCS_DATA = docsData as DocsData;

const DOCS_TITLE = "Documentation — Zylra";
const DOCS_DESCRIPTION =
  "Zylra documentation: install the desktop app, use the command-line client, deploy the browser extension, and read the release, signing and licensing notes.";
const DOCS_KEYWORDS =
  "Zylra documentation, zylra-cli, install.sh, browser extension, release signing, MIT license";

/** Canonical URL of the documentation index or one documentation page. */
export function docsPath(slug: string | null = null): string {
  return `${SITE_URL}/docs/${slug ? `${slug}/` : ""}`;
}

function docEntry(slug: string | null): DocMeta | null {
  if (!slug) return null;
  return DOCS_DATA.docs.find((doc) => doc.slug === slug) ?? null;
}

function docGroupTitle(doc: DocMeta): string {
  return DOCS_DATA.groups.find((group) => group.id === doc.group)?.title ?? doc.group;
}

function docTitle(doc: DocMeta | null): string {
  return doc ? `${doc.title} — Zylra Docs` : DOCS_TITLE;
}

function docDescription(doc: DocMeta | null): string {
  return doc ? doc.summary : DOCS_DESCRIPTION;
}

function docsJsonLd(slug: string | null): Record<string, unknown> {
  const doc = docEntry(slug);
  const canonical = docsPath(slug);
  const home = `${SITE_URL}/`;
  const docsIndex = docsPath(null);
  const title = docTitle(doc);
  const description = docDescription(doc);
  const ogImage = OG_IMAGES.en;
  const breadcrumbItems: Array<Record<string, unknown>> = [
    { "@type": "ListItem", position: 1, name: SITE_NAME, item: home },
    { "@type": "ListItem", position: 2, name: "Documentation", item: docsIndex },
  ];
  if (doc) {
    breadcrumbItems.push({
      "@type": "ListItem",
      position: 3,
      name: doc.label,
      item: canonical,
    });
  }

  const organization = {
    "@type": "Organization",
    "@id": `${SITE_URL}/#organization`,
    name: SITE_NAME,
    url: home,
    logo: {
      "@type": "ImageObject",
      url: `${SITE_URL}/zylra-icon-512.png`,
      width: 512,
      height: 512,
    },
    sameAs: [REPO_URL],
  };
  const website = {
    "@type": "WebSite",
    "@id": `${SITE_URL}/#website`,
    url: home,
    name: SITE_NAME,
    alternateName: "Zylra download manager",
    inLanguage: ["en"],
    publisher: { "@id": `${SITE_URL}/#organization` },
  };
  const app = {
    "@type": "SoftwareApplication",
    "@id": `${SITE_URL}/#software`,
    name: SITE_NAME,
    alternateName: "Zylra download manager",
    url: home,
    applicationCategory: "UtilitiesApplication",
    applicationSubCategory: "Download manager",
    operatingSystem: "Windows, macOS, Linux",
    license: "https://opensource.org/licenses/MIT",
    isAccessibleForFree: true,
    offers: { "@type": "Offer", price: "0", priceCurrency: "USD" },
    downloadUrl: `${REPO_URL}/releases/latest`,
    codeRepository: REPO_URL,
    inLanguage: "en",
    publisher: { "@id": `${SITE_URL}/#organization` },
    ...(VERSION ? { softwareVersion: VERSION } : {}),
  };
  const webPage = {
    "@type": doc ? "WebPage" : "CollectionPage",
    "@id": `${canonical}#webpage`,
    url: canonical,
    name: title,
    description,
    inLanguage: "en",
    isPartOf: { "@id": `${SITE_URL}/#website` },
    about: { "@id": `${SITE_URL}/#software` },
    primaryImageOfPage: {
      "@type": "ImageObject",
      url: ogImage,
      width: 1200,
      height: 630,
    },
    dateModified: SITE_UPDATED,
    breadcrumb: { "@id": `${canonical}#breadcrumb` },
    publisher: { "@id": `${SITE_URL}/#organization` },
    ...(doc
      ? {}
      : {
          hasPart: {
            "@type": "ItemList",
            itemListElement: DOCS_DATA.docs.map((entry, index) => ({
              "@type": "ListItem",
              position: index + 1,
              name: entry.title,
              url: docsPath(entry.slug),
            })),
          },
        }),
  };
  const article = doc
    ? [
        {
          "@type": "TechArticle",
          "@id": `${canonical}#article`,
          headline: doc.title,
          description: doc.summary,
          inLanguage: "en",
          dateModified: SITE_UPDATED,
          mainEntityOfPage: { "@id": `${canonical}#webpage` },
          author: { "@id": `${SITE_URL}/#organization` },
          publisher: { "@id": `${SITE_URL}/#organization` },
          about: { "@id": `${SITE_URL}/#software` },
          articleSection: docGroupTitle(doc),
        },
      ]
    : [];

  return {
    "@context": "https://schema.org",
    "@graph": [
      organization,
      website,
      app,
      webPage,
      ...article,
      {
        "@type": "BreadcrumbList",
        "@id": `${canonical}#breadcrumb`,
        itemListElement: breadcrumbItems,
      },
    ],
  };
}

/** All SEO-related head tags for a documentation page, newline-free per tag. */
export function docsHead(slug: string | null = null): string {
  const doc = docEntry(slug);
  const canonical = docsPath(slug);
  const ogImage = OG_IMAGES.en;
  const title = docTitle(doc);
  const description = docDescription(doc);
  const ogType = doc ? "article" : "website";
  const ld = JSON.stringify(docsJsonLd(slug)).replaceAll("<", "\\u003c");
  const tags = [
    `<title>${escapeAttr(title)}</title>`,
    `<meta name="description" content="${escapeAttr(description)}" />`,
    `<meta name="robots" content="index, follow, max-image-preview:large, max-snippet:-1, max-video-preview:-1" />`,
    `<meta name="keywords" content="${escapeAttr(DOCS_KEYWORDS)}" />`,
    `<meta name="author" content="Zylra contributors" />`,
    `<meta name="application-name" content="Zylra" />`,
    `<meta name="apple-mobile-web-app-title" content="Zylra" />`,
    `<link rel="canonical" href="${canonical}" />`,
    `<link rel="sitemap" type="application/xml" title="Sitemap" href="${SITE_URL}/sitemap.xml" />`,
    `<meta property="article:modified_time" content="${SITE_UPDATED}" />`,
    `<link rel="icon" href="${BASE}favicon.ico" sizes="any" />`,
    `<link rel="icon" href="${BASE}zylra-logo.svg" type="image/svg+xml" />`,
    `<link rel="icon" href="${BASE}favicon-32x32.png" type="image/png" sizes="32x32" />`,
    `<link rel="apple-touch-icon" href="${BASE}apple-touch-icon.png" sizes="180x180" />`,
    `<link rel="manifest" href="${BASE}manifest.webmanifest" />`,
    `<meta property="og:site_name" content="Zylra" />`,
    `<meta property="og:type" content="${ogType}" />`,
    `<meta property="og:url" content="${canonical}" />`,
    `<meta property="og:title" content="${escapeAttr(title)}" />`,
    `<meta property="og:description" content="${escapeAttr(description)}" />`,
    `<meta property="og:locale" content="en_US" />`,
    `<meta property="og:image" content="${ogImage}" />`,
    `<meta property="og:image:type" content="image/png" />`,
    `<meta property="og:image:width" content="1200" />`,
    `<meta property="og:image:height" content="630" />`,
    `<meta property="og:image:alt" content="${escapeAttr(doc ? `${doc.title} — Zylra Docs` : title)}" />`,
    `<meta name="twitter:card" content="summary_large_image" />`,
    `<meta name="twitter:title" content="${escapeAttr(title)}" />`,
    `<meta name="twitter:description" content="${escapeAttr(description)}" />`,
    `<meta name="twitter:image" content="${ogImage}" />`,
    `<meta name="twitter:image:alt" content="${escapeAttr(doc ? `${doc.title} — Zylra Docs` : title)}" />`,
    `<script type="application/ld+json" data-seo-ld="true">${ld}</script>`,
  ];
  return tags.join("\n    ");
}

/** Keeps document.title, description, canonical, Open Graph and JSON-LD in
    sync for a documentation page rendered on the client. */
export function applyDocsSeo(slug: string | null = null): void {
  if (typeof document === "undefined") return;
  const doc = docEntry(slug);
  const canonical = docsPath(slug);
  const title = docTitle(doc);
  const description = docDescription(doc);
  const ogImage = OG_IMAGES.en;
  document.title = title;
  upsertMeta("name", "description", description);
  upsertMeta("name", "keywords", DOCS_KEYWORDS);
  upsertMeta("property", "og:type", doc ? "article" : "website");
  upsertMeta("property", "og:url", canonical);
  upsertMeta("property", "og:title", title);
  upsertMeta("property", "og:description", description);
  upsertMeta("property", "og:locale", "en_US");
  upsertMeta("property", "og:image", ogImage);
  upsertMeta("property", "og:image:alt", doc ? `${doc.title} — Zylra Docs` : title);
  upsertMeta("name", "twitter:title", title);
  upsertMeta("name", "twitter:description", description);
  upsertMeta("name", "twitter:image", ogImage);
  upsertMeta("name", "twitter:image:alt", doc ? `${doc.title} — Zylra Docs` : title);
  let link = document.head.querySelector<HTMLLinkElement>('link[rel="canonical"]');
  if (!link) {
    link = document.createElement("link");
    link.rel = "canonical";
    document.head.appendChild(link);
  }
  link.href = canonical;
  const ld = document.head.querySelector('script[data-seo-ld]');
  if (ld) ld.textContent = JSON.stringify(docsJsonLd(slug)).replaceAll("<", "\\u003c");
  document.documentElement.lang = "en";
  document.documentElement.dir = "ltr";
}
