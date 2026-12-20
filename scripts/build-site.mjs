// Builds the marketing site into docs/ without deleting tracked files that
// live next to the generated output (docs/perf/). Vite copies website/public/
// (including the extension artifacts) and writes the new hashed assets; only
// the stale generated asset directory and root index are removed first.
import { execFileSync } from "node:child_process";
import { existsSync, rmSync } from "node:fs";
import { join } from "node:path";

const root = process.cwd();
const npm = process.platform === "win32" ? "npm.cmd" : "npm";

for (const name of ["assets", "index.html", "ar"]) {
  const target = join(root, "docs", name);
  if (existsSync(target)) rmSync(target, { recursive: true, force: true });
}

execFileSync(npm, ["run", "build"], { cwd: join(root, "website"), stdio: "inherit" });
execFileSync(process.execPath, [join(root, "scripts", "build-demo.mjs")], {
  cwd: root,
  stdio: "inherit",
});
