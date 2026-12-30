// Renders the repository docs/*.md files into src/docs.generated.json for the
// site's /docs/ pages. The repo files stay the source of truth: markdown is
// rendered here, relative links are rewritten to site routes, and the result
// is committed so hosts that only build the website/ folder (Vercel) do not
// need the repository around. Run through `npm run build:site`, or directly:
//   node website/scripts/docs-sync.mjs          (rewrite the JSON)
//   node website/scripts/docs-sync.mjs --check  (fail when it is stale)
import { readFileSync, writeFileSync } from "node:fs";
import { posix } from "node:path";
import { fileURLToPath } from "node:url";
import { Marked } from "marked";

const REPO_ROOT = new URL("../../", import.meta.url);
const OUT_FILE = new URL("../src/docs.generated.json", import.meta.url);
const REPO_URL = "https://github.com/Aetherdz/zylra";

/* Order is the order of the sidebar, the numbering (01…) and prev/next. */
const GROUPS = [
  { id: "start", title: "Install and use" },
  { id: "release", title: "Release and policy" },
];

const DOCS = [
  {
    slug: "install",
    file: "docs/install.md",
    group: "start",
    label: "Installer",
    summary:
      "The one-line install scripts for Linux, macOS and Windows: what they fetch, how they verify it, and every option they accept.",
  },
  {
    slug: "cli",
    file: "docs/cli.md",
    group: "start",
    label: "CLI",
    summary:
      "zylra-cli (zy) drives the running desktop app from a terminal: install, commands, JSON output, exit codes, the bridge contract and examples.",
  },
  {
    slug: "extension-windows",
    file: "docs/extension/windows-install.md",
    group: "start",
    label: "Windows extension",
    summary:
      "Installing the browser extension on Windows for one person or a managed fleet, and why Firefox stays a manual load.",
  },
  {
    slug: "extension-uninstall",
    file: "docs/extension/uninstall.md",
    group: "start",
    label: "Uninstall extension",
    summary:
      "What uninstalling the desktop app leaves behind, and how to remove the policy, the extension and native-host files first.",
  },
  {
    slug: "packages",
    file: "docs/packages.md",
    group: "release",
    label: "Package manifests",
    summary:
      "The winget, Homebrew and AUR manifests kept in packaging/: what is prepared, what is not published, and how to build them locally.",
  },
  {
    slug: "store-submission",
    file: "docs/extension/store-submission.md",
    group: "release",
    label: "Store submission",
    summary:
      "Chrome Web Store and Firefox Add-ons packages, the 1.0.6 artifacts and the manual submission steps the owner runs.",
  },
  {
    slug: "release-signing",
    file: "docs/release-signing.md",
    group: "release",
    label: "Release signing",
    summary:
      "How release.yml signs updater artifacts and OS bundles, which secrets the repository needs, and what stays optional.",
  },
  {
    slug: "licensing",
    file: "docs/LICENSING.md",
    group: "release",
    label: "Licensing",
    summary:
      "Why Zylra is MIT, the clean-room rules the code follows and the alternatives that were rejected.",
  },
];

const slugByFile = new Map(DOCS.map((doc) => [doc.file, doc.slug]));

function escapeHtml(value) {
  return value
    .replaceAll("&", "&amp;")
    .replaceAll("<", "&lt;")
    .replaceAll(">", "&gt;")
    .replaceAll('"', "&quot;");
}

function headingText(raw) {
  return raw
    .replace(/`([^`]*)`/g, "$1")
    .replace(/\[([^\]]*)\]\([^)]*\)/g, "$1")
    .replace(/[*_~]/g, "")
    .trim();
}

function slugify(raw) {
  const base = headingText(raw)
    .toLowerCase()
    .replace(/[^a-z0-9]+/g, "-")
    .replace(/^-+|-+$/g, "");
  return base || "section";
}

function resolveHref(href, file) {
  if (!href || /^(?:[a-z][a-z0-9+.-]*:|\/\/|#|\/)/i.test(href)) return href;
  const [pathPart, ...rest] = href.split("#");
  const hash = rest.length > 0 ? `#${rest.join("#")}` : "";
  const resolved = posix
    .normalize(posix.join(posix.dirname(`/${file}`), pathPart))
    .replace(/^\/+/, "");
  const isDir = pathPart.endsWith("/") || !posix.extname(resolved);
  if (!isDir) {
    const slug = slugByFile.get(resolved);
    if (slug) return `/docs/${slug}/${hash}`;
  }
  const kind = isDir ? "tree" : "blob";
  return `${REPO_URL}/${kind}/main/${resolved}${hash}`;
}

/* `context` is swapped before each parse so one engine can serve every file
   while the renderer knows which document it is rewriting links for. */
const context = { file: "", ids: new Map() };

function uniqueId(raw) {
  const base = slugify(raw);
  const seen = context.ids.get(base) ?? 0;
  context.ids.set(base, seen + 1);
  return seen === 0 ? base : `${base}-${seen + 1}`;
}

const engine = new Marked({
  gfm: true,
  renderer: {
    heading(token) {
      const id = uniqueId(token.text);
      return `<h${token.depth} id="${id}">${this.parser.parseInline(token.tokens)}</h${token.depth}>`;
    },
    link(token) {
      const href = resolveHref(token.href, context.file);
      const external = /^https?:\/\//.test(href);
      const title = token.title ? ` title="${escapeHtml(token.title)}"` : "";
      const target = external ? ' target="_blank" rel="noreferrer"' : "";
      return `<a href="${escapeHtml(href)}"${title}${target}>${this.parser.parseInline(token.tokens)}</a>`;
    },
    code(token) {
      const lang = (token.lang || "").trim().split(/\s+/)[0];
      const cls = lang ? ` class="language-${escapeHtml(lang)}"` : "";
      return (
        `<figure class="doc-code">` +
        `<figcaption class="doc-code-bar">` +
        `<span class="doc-code-lang">${escapeHtml(lang || "text")}</span>` +
        `<button class="doc-copy" type="button">Copy</button>` +
        `</figcaption>` +
        `<pre><code${cls}>${escapeHtml(token.text)}</code></pre>` +
        `</figure>`
      );
    },
  },
});

function renderDoc(doc) {
  const raw = readFileSync(new URL(doc.file, REPO_ROOT), "utf8");
  const lines = raw.split("\n");
  const h1Index = lines.findIndex((line) => /^#\s+/.test(line));
  if (h1Index === -1) {
    throw new Error(`docs-sync: ${doc.file} has no "# " heading`);
  }
  const title = headingText(lines[h1Index].replace(/^#\s+/, ""));
  lines.splice(h1Index, 1);
  const body = lines.join("\n").trim();

  context.file = doc.file;
  context.ids = new Map();
  const tokens = engine.lexer(body, { gfm: true });
  const toc = tokens
    .filter((token) => token.type === "heading" && (token.depth === 2 || token.depth === 3))
    .map((token) => ({
      id: uniqueId(token.text),
      text: headingText(token.text),
      depth: token.depth,
    }));

  context.ids = new Map();
  let html = engine.parse(body);
  html = html
    .replaceAll("<table>", '<div class="doc-table"><table>')
    .replaceAll("</table>", "</table></div>")
    .trim();

  return { ...doc, title, toc, html };
}

const docs = DOCS.map(renderDoc);
const output = `${JSON.stringify({ groups: GROUPS, docs }, null, 2)}\n`;

if (process.argv.includes("--check")) {
  let current = "";
  try {
    current = readFileSync(OUT_FILE, "utf8");
  } catch {
    current = "";
  }
  if (current !== output) {
    console.error("docs-sync: src/docs.generated.json is stale; run `npm run docs:sync`");
    process.exit(1);
  }
  console.log(`docs-sync: ${docs.length} documents up to date`);
} else {
  writeFileSync(OUT_FILE, output);
  console.log(
    `docs-sync: wrote ${docs.length} documents to src/docs.generated.json (${output.length} bytes)`,
  );
}
