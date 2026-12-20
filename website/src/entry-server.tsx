import { renderToString } from "react-dom/server";
import App, { copy, type Lang } from "./App";
import { seoHead } from "./seo";

/* Used only at build time by scripts/prerender.mjs to write the static
   English (/) and Arabic (/ar/) pages. The client bundle never imports this. */
export function render(lang: Lang): { html: string; head: string } {
  const html = renderToString(<App initialLang={lang} />);
  const head = seoHead(lang, copy[lang]);
  return { html, head };
}
