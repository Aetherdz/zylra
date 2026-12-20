import { mkdirSync, readFileSync, writeFileSync } from "node:fs";
import { resolve } from "node:path";
import { createServer, defineConfig, type Plugin } from "vite";
import react from "@vitejs/plugin-react";

const pkg = JSON.parse(
  readFileSync(new URL("./package.json", import.meta.url), "utf8"),
) as { version: string };

// Vercel sets VERCEL=1 and expects the output in dist/ served from /. GitHub
// Pages serves the same build under /zylra/ into the tracked ../docs folder.
// SITE_BASE still overrides the base for any other host.
const onVercel = Boolean(process.env.VERCEL);
const base = process.env.SITE_BASE ?? (onVercel ? "/" : "/zylra/");

/* The six prerendered pages: English at the root, every other language under
   its short path (zh-CN uses /zh/). Mirrors LANGUAGE_PATH in src/i18n.ts. */
const PAGES = [
  { lang: "en", dir: "" },
  { lang: "ar", dir: "ar" },
  { lang: "ru", dir: "ru" },
  { lang: "zh-CN", dir: "zh" },
  { lang: "fr", dir: "fr" },
  { lang: "hi", dir: "hi" },
] as const;

type PageLang = (typeof PAGES)[number]["lang"];

/* Writes real HTML for every language after the client bundle: the page copy,
   FAQ and JSON-LD are present before JavaScript runs, which is what search
   crawlers and AI answer engines read. Runs on every `vite build` (including
   the bare `vite build` the Vercel project uses). */
function seoPrerender(): Plugin {
  let root = "";
  let outDir = "";
  let configBase = "/";
  return {
    name: "zylra-seo-prerender",
    apply: "build",
    configResolved(config) {
      root = config.root;
      outDir = resolve(config.root, config.build.outDir);
      configBase = config.base;
    },
    async closeBundle() {
      const server = await createServer({
        configFile: false,
        root,
        base: configBase,
        logLevel: "error",
        appType: "custom",
        plugins: [react()],
        define: { __APP_VERSION__: JSON.stringify(pkg.version) },
        optimizeDeps: { noDiscovery: true, include: [] },
        server: { middlewareMode: true, hmr: false },
      });
      const rendered = new Map<PageLang, { html: string; head: string }>();
      try {
        const mod = (await server.ssrLoadModule("/src/entry-server.tsx")) as {
          render: (lang: PageLang) => { html: string; head: string };
        };
        for (const { lang } of PAGES) rendered.set(lang, mod.render(lang));
      } finally {
        await server.close();
      }

      const template = readFileSync(resolve(outDir, "index.html"), "utf8");
      if (!template.includes("<!--seo:start-->") || !template.includes("<!--seo:end-->")) {
        throw new Error("seo-prerender: index.html is missing the <!--seo:start--> / <!--seo:end--> markers");
      }

      const page = (lang: PageLang, renderedPage: { html: string; head: string }) => {
        const dir = lang === "ar" ? "rtl" : "ltr";
        return template
          .replace(/<html lang="[^"]*" dir="[^"]*">/, () => `<html lang="${lang}" dir="${dir}">`)
          .replace(/<!--seo:start-->[\s\S]*?<!--seo:end-->/, () => renderedPage.head)
          .replace(/<div id="root">\s*<\/div>/, () => `<div id="root">${renderedPage.html}</div>`);
      };

      for (const { lang, dir } of PAGES) {
        const renderedPage = rendered.get(lang);
        if (!renderedPage) throw new Error(`seo-prerender: missing render for ${lang}`);
        if (dir) {
          mkdirSync(resolve(outDir, dir), { recursive: true });
          writeFileSync(resolve(outDir, dir, "index.html"), page(lang, renderedPage));
        } else {
          writeFileSync(resolve(outDir, "index.html"), page(lang, renderedPage));
        }
      }
      console.log(
        `seo-prerender: wrote ${PAGES.length} pages (${PAGES.map((p) => (p.dir ? `${p.dir}/` : "/")).join(", ")}; ${onVercel ? "vercel" : "pages"} base ${configBase})`,
      );
    },
  };
}

export default defineConfig({
  base,
  plugins: [react(), seoPrerender()],
  define: {
    __APP_VERSION__: JSON.stringify(pkg.version),
  },
  build: {
    outDir: onVercel ? "dist" : "../docs",
    // docs/ also holds tracked files (perf evidence, extension notes) that
    // scripts/build-site.mjs preserves while removing stale generated assets.
    emptyOutDir: onVercel,
  },
});
