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

for (const name of ["assets", "index.html", "ar", "ru", "zh", "fr", "hi", "windows-extension-help"]) {
  const target = join(root, "docs", name);
  if (existsSync(target)) rmSync(target, { recursive: true, force: true });
}

execFileSync(npm, ["run", "build"], { cwd: join(root, "website"), stdio: "inherit" });

// docs/ is the GitHub Pages mirror. Send its pages to the canonical host while
// keeping docs/app/ usable as the iframe demo source on hosts without a local
// copy of the app.
for (const [file, path] of [
  ["index.html", "/"],
  ["ar/index.html", "/ar/"],
  ["ru/index.html", "/ru/"],
  ["zh/index.html", "/zh/"],
  ["fr/index.html", "/fr/"],
  ["hi/index.html", "/hi/"],
  ["windows-extension-help/index.html", "/windows-extension-help/"],
  ["ar/windows-extension-help/index.html", "/ar/windows-extension-help/"],
  ["ru/windows-extension-help/index.html", "/ru/windows-extension-help/"],
  ["zh/windows-extension-help/index.html", "/zh/windows-extension-help/"],
  ["fr/windows-extension-help/index.html", "/fr/windows-extension-help/"],
  ["hi/windows-extension-help/index.html", "/hi/windows-extension-help/"],
]) {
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
