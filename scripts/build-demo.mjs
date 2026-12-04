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

console.log(`demo built into docs/app with base ${base}`);
