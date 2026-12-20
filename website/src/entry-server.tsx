import { renderToString } from "react-dom/server";
import App from "./App";
import { copy, type Lang } from "./i18n";
import { seoHead } from "./seo";

/* Used only at build time by vite.config.ts to write the six static pages
   (/, /ar/, /ru/, /zh/, /fr/, /hi/). The client bundle never imports this. */
export function render(lang: Lang): { html: string; head: string } {
  const html = renderToString(<App initialLang={lang} />);
  const head = seoHead(lang, copy[lang]);
  return { html, head };
}
