// Builds a standalone copy of the command-line client for release assets or
// local use at src-tauri/binaries/zylra-cli-<target-triple>[.exe]. The desktop
// installers pick up the Cargo bin target `src/bin/zylra-cli/` directly;
// `bundle.externalBin` only lists the native-messaging sidecar (zylra-host).
//
// The desktop app is `zylra`; this script only builds `zylra-cli` and never
// touches the staged native-messaging host (`zylra-host-*`).
import { execFileSync } from "node:child_process";
import {
  chmodSync,
  copyFileSync,
  existsSync,
  mkdirSync,
  readdirSync,
  readFileSync,
  rmSync,
  statSync,
} from "node:fs";
import { dirname, isAbsolute, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const root = resolve(dirname(fileURLToPath(import.meta.url)), "..");
const tauriDir = join(root, "src-tauri");
const stageDir = join(tauriDir, "binaries");
const windows = process.platform === "win32";
const exe = windows ? ".exe" : "";

function hostTriple() {
  const out = execFileSync("rustc", ["-vV"], { encoding: "utf8" });
  const match = /^host:\s*(\S+)$/m.exec(out);
  if (!match) {
    throw new Error("cannot determine the Rust host triple from `rustc -vV`");
  }
  return match[1];
}

const triple = process.env.ZYLRA_CLI_TRIPLE || hostTriple();
const targetDir = process.env.CARGO_TARGET_DIR
  ? isAbsolute(process.env.CARGO_TARGET_DIR)
    ? process.env.CARGO_TARGET_DIR
    : join(root, process.env.CARGO_TARGET_DIR)
  : join(tauriDir, "target");

console.log(`Building zylra-cli for ${triple}…`);
execFileSync(
  "cargo",
  [
    "build",
    "--release",
    "--manifest-path",
    join(tauriDir, "Cargo.toml"),
    "--bin",
    "zylra-cli",
  ],
  { stdio: "inherit", cwd: root, env: process.env },
);

const built = join(targetDir, "release", `zylra-cli${exe}`);
if (!existsSync(built)) {
  throw new Error(`expected the CLI binary at ${built}`);
}

mkdirSync(stageDir, { recursive: true });
const stagedName = `zylra-cli-${triple}${exe}`;
const staged = join(stageDir, stagedName);
copyFileSync(built, staged);

if (statSync(staged).size === 0) {
  throw new Error("staged CLI binary is empty");
}
if (!windows) {
  chmodSync(staged, 0o755);
}

const version = readFileSync(join(tauriDir, "Cargo.toml"), "utf8").match(
  /^version\s*=\s*"([^"]+)"/m,
)?.[1];

console.log(`Staged zylra-cli ${version ?? ""} → ${staged}`);

// Remove only stale CLI builds; zylra-host files are owned by build-sidecar.mjs.
for (const name of readdirSync(stageDir)) {
  if (!name.startsWith("zylra-cli-")) continue;
  if (name === stagedName) continue;
  rmSync(join(stageDir, name), { recursive: true, force: true });
}
