// Builds the marketing site into docs/ without deleting tracked files that
// live next to the generated output (docs/perf/). Vite copies website/public/
// (including the extension artifacts) and writes the new hashed assets; only
// the stale generated asset directory and prerendered language pages are
// removed first.
import { execFileSync } from "node:child_process";
import { existsSync, readFileSync, rmSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const npm = process.platform === "win32" ? "npm.cmd" : "npm";
const CANONICAL = "https://zylra.aether-dz.cv";

// Mirrors LANGS and PAGE_SLUGS in website/vite.config.ts and website/src/i18n.ts.
const LANGS = [
  { prefix: "" },
  { prefix: "ar" },
  { prefix: "ru" },
  { prefix: "zh" },
  { prefix: "fr" },
  { prefix: "hi" },
];
const PAGE_SLUGS = [
  "features",
  "browser-extension",
  "download",
  "command-line",
  "faq",
  "windows-extension-help",
];

// English documentation pages rendered from docs/*.md (website/scripts/docs-sync.mjs).
const DOCS = JSON.parse(
  readFileSync(join(root, "website", "src", "docs.generated.json"), "utf8"),
).docs;

for (const name of [
  "assets",
  "index.html",
  "docs",
  ...LANGS.map(({ prefix }) => prefix).filter(Boolean),
  ...PAGE_SLUGS,
]) {
  const target = join(root, "docs", name);
  if (existsSync(target)) rmSync(target, { recursive: true, force: true });
}

// Refresh the markdown backing /docs/ before Vite prerenders it.
execFileSync(process.execPath, [join(root, "website", "scripts", "docs-sync.mjs")], {
  cwd: root,
  stdio: "inherit",
});

execFileSync(npm, ["run", "build"], { cwd: join(root, "website"), stdio: "inherit" });

// docs/ is the GitHub Pages mirror. Send its pages to the canonical host while
// keeping docs/app/ usable as the iframe demo source on hosts without a local
// copy of the app.
const pages = [
  ...LANGS.map(({ prefix }) => ({
    file: prefix ? `${prefix}/index.html` : "index.html",
    path: prefix ? `/${prefix}/` : "/",
  })),
  ...LANGS.flatMap(({ prefix }) =>
    PAGE_SLUGS.map((slug) => {
      const dir = prefix ? `${prefix}/${slug}` : slug;
      return { file: `${dir}/index.html`, path: `/${dir}/` };
    }),
  ),
  { file: "docs/index.html", path: "/docs/" },
  ...DOCS.map((doc) => ({
    file: `docs/${doc.slug}/index.html`,
    path: `/docs/${doc.slug}/`,
  })),
];

for (const { file, path } of pages) {
  const target = join(root, "docs", file);
  if (!existsSync(target)) continue;
  const html = readFileSync(target, "utf8");
  if (html.includes('http-equiv="refresh"')) continue;
  const tag = `<meta http-equiv="refresh" content="0; url=${CANONICAL}${path}" />`;
  writeFileSync(target, html.replace("</head>", `    ${tag}\n  </head>`));
}

execFileSync(process.execPath, [join(root, "scripts", "build-demo.mjs")], {
  cwd: root,
  stdio: "inherit",
});
