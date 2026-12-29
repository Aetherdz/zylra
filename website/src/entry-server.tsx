import { renderToString } from "react-dom/server";
import App from "./App";
import { HELP_COPY, copy, type Lang, type Page } from "./i18n";
import { seoHead } from "./seo";

/* Used only at build time by vite.config.ts to write the static pages: the
   home page, six secondary pages and the Windows help article in each of the
   six languages. The client bundle never imports this. */
export function render(
  lang: Lang,
  page: Page = "home",
): { html: string; head: string } {
  const html = renderToString(<App initialLang={lang} initialPage={page} />);
  const head = seoHead(lang, page === "help" ? HELP_COPY[lang] : copy[lang], page);
  return { html, head };
}
