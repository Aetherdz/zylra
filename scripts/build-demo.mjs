// Builds the runnable demo of the desktop interface into docs/app so the
// website can embed the real UI in an iframe under /zylra/app/.
import { execFileSync } from "node:child_process";
import { readdirSync, readFileSync, writeFileSync } from "node:fs";
import { join } from "node:path";

const base = "/zylra/app/";
const npx = process.platform === "win32" ? "npx.cmd" : "npx";

execFileSync(npx, ["vite", "build", "--base", base, "--outDir", "docs/app", "--emptyOutDir"], {
  stdio: "inherit",
  shell: process.platform === "win32",
});

// Font faces are authored with root-absolute /fonts/... URLs that work for the
// desktop bundle. Inside docs/app they must point at the demo's own copy.
const assets = join("docs", "app", "assets");
for (const file of readdirSync(assets)) {
  if (!file.endsWith(".css")) continue;
  const path = join(assets, file);
  const css = readFileSync(path, "utf8");
  writeFileSync(path, css.replaceAll("url(/fonts/", `url(${base}fonts/`));
}

// The demo is an interactive preview of the app, not indexable content: keep
// it out of search results so the marketing page is the only entry point.
const demoIndex = join("docs", "app", "index.html");
const html = readFileSync(demoIndex, "utf8");
if (!html.includes('name="robots"')) {
  writeFileSync(
    demoIndex,
    html.replace("<head>", '<head>\n    <meta name="robots" content="noindex, nofollow" />'),
  );
}

console.log(`demo built into docs/app with base ${base}`);
