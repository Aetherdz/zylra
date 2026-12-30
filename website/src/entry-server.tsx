import { renderToString } from "react-dom/server";
import App from "./App";
import DocsPage from "./DocsPage";
import { HELP_COPY, copy, type Lang, type Page } from "./i18n";
import { seoHead } from "./seo";
import { docsHead } from "./docsSeo";

/* Used only at build time by vite.config.ts to write the static pages: the
   home page, six secondary pages and the Windows help article in each of the
   six languages, plus the English documentation pages under /docs/. The
   client bundle never imports this. */
export function render(
  lang: Lang,
  page: Page = "home",
): { html: string; head: string } {
  const html = renderToString(<App initialLang={lang} initialPage={page} />);
  const head = seoHead(lang, page === "help" ? HELP_COPY[lang] : copy[lang], page);
  return { html, head };
}

/** One documentation page: null renders the /docs/ index, a slug one page. */
export function renderDocs(slug: string | null = null): { html: string; head: string } {
  const html = renderToString(<DocsPage slug={slug} />);
  return { html, head: docsHead(slug) };
}
