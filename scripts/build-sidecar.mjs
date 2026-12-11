// Builds the native messaging host and stages it where Tauri expects a
// sidecar: src-tauri/binaries/zylra-host-<target-triple>[.exe]
//
// Tauri copies that file next to the application binary in every bundle, which
// is exactly where ext_install looks first. Without it, "Install bridge" has
// nothing to install on a machine that never built the host from source.
import { execFileSync } from "node:child_process";
import { copyFileSync, existsSync, mkdirSync, readFileSync, rmSync } from "node:fs";
import { dirname, isAbsolute, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const hostDir = join(root, "native-host");
const stageDir = join(root, "src-tauri", "binaries");
const windows = process.platform === "win32";
const exe = windows ? ".exe" : "";

function hostTriple() {
  const out = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  const match = /^host:\s*(\S+)$/m.exec(out);
  if (!match) throw new Error("cannot determine the Rust host triple from `rustc -vV`");
  return match[1];
}

const triple = process.env.ZYLRA_SIDECAR_TRIPLE || hostTriple();
const targetDir = process.env.CARGO_TARGET_DIR
  ? isAbsolute(process.env.CARGO_TARGET_DIR)
    ? process.env.CARGO_TARGET_DIR
    : join(root, process.env.CARGO_TARGET_DIR)
  : join(hostDir, "target");

console.log(`Building zylra-host for ${triple}…`);
execFileSync(
  "cargo",
  ["build", "--release", "--manifest-path", join(hostDir, "Cargo.toml")],
  { stdio: "inherit", cwd: root, env: process.env },
);

const built = join(targetDir, "release", `zylra-host${exe}`);
if (!existsSync(built)) {
  throw new Error(`expected the host binary at ${built}`);
}

mkdirSync(stageDir, { recursive: true });
const staged = join(stageDir, `zylra-host-${triple}${exe}`);
copyFileSync(built, staged);

// A sidecar that cannot execute is worse than no sidecar: fail early.
if (!windows) {
  const { chmodSync, statSync } = await import("node:fs");
  chmodSync(staged, 0o755);
  if (statSync(staged).size === 0) throw new Error("staged sidecar is empty");
}

const version = readFileSync(join(hostDir, "Cargo.toml"), "utf8").match(
  /^version\s*=\s*"([^"]+)"/m,
)?.[1];

console.log(`Staged zylra-host ${version ?? ""} → ${staged}`);

// Nothing else in the folder is used; keep only the current sidecar to avoid
// shipping a stale binary for another architecture.
for (const name of (await import("node:fs")).readdirSync(stageDir)) {
  if (name === `zylra-host-${triple}${exe}`) continue;
  rmSync(join(stageDir, name), { recursive: true, force: true });
}
