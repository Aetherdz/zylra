#!/usr/bin/env bash
# Builds the release artifacts for the Zylra browser extension and its native
# host, then writes checksums.
#
#   ./scripts/package-extension.sh              # build + zip + host binary
#   ./scripts/package-extension.sh --skip-build # re-zip what is already built
#   ./scripts/package-extension.sh --crx        # also pack a signed .crx
#   ./scripts/package-extension.sh --release    # pack, verify key, publish
#
# --release requires extension/keys/zylra.pem and a successful CRX3 key check;
# it exits non-zero when the key is missing and only then moves both update
# manifests to the built version. Plain and --crx builds keep exiting 0.
#
# Nothing is uploaded anywhere. Individual users load the unpacked folder (or
# the zip contents) from the browser's developer page; managed fleets use the
# policy templates in policy/.

set -euo pipefail

repo_root="$(cd -- "$(dirname -- "${BASH_SOURCE[0]}")/.." && pwd)"
extension_dir="$repo_root/extension"
host_dir="$repo_root/native-host"
policy_dir="$repo_root/policy"

skip_build=0
pack_crx=0
release_mode=0
for arg in "$@"; do
  case "$arg" in
    --skip-build) skip_build=1 ;;
    --crx) pack_crx=1 ;;
    --release) pack_crx=1 release_mode=1 ;;
    -h|--help)
      sed -n '2,14p' "${BASH_SOURCE[0]}" | sed 's/^# \{0,1\}//'
      exit 0
      ;;
    *)
      echo "unknown option: $arg" >&2
      exit 2
      ;;
  esac
done

version="$(node -p "require('$extension_dir/package.json').version")"
release_file="$extension_dir/release.json"
if [[ ! -f "$release_file" ]]; then
  echo "missing $release_file (source/published version file)" >&2
  exit 1
fi
source_version="$(node -p "require('$release_file').source")"
if [[ "$source_version" != "$version" ]]; then
  echo "extension/release.json source $source_version != package.json $version" >&2
  exit 1
fi
out="$repo_root/dist/extension/$version"
mkdir -p "$out"
rm -f "$out"/SHA256SUMS.txt

echo "Zylra extension $version → $out"

if [[ $skip_build -eq 0 ]]; then
  if [[ ! -d "$extension_dir/node_modules" ]]; then
    echo "Installing extension dependencies…"
    (cd "$extension_dir" && npm install)
  fi
  echo "Building Chromium and Firefox bundles…"
  (cd "$extension_dir" && npx wxt zip && npx wxt zip -b firefox --mv3)
fi

for target in chrome firefox; do
  zip="$extension_dir/.output/zylra-extension-$version-$target.zip"
  if [[ ! -f "$zip" ]]; then
    echo "missing $zip; run without --skip-build" >&2
    exit 1
  fi
  cp "$zip" "$out/"
done

if [[ $skip_build -eq 0 ]]; then
  echo "Building zylra-host (release)…"
  (cd "$host_dir" && cargo build --release)
fi

case "$(uname -s)" in
  Linux) host_os="linux" ;;
  Darwin) host_os="macos" ;;
  MINGW*|MSYS*|CYGWIN*) host_os="windows" ;;
  *)
    echo "unsupported platform for packaging: $(uname -s)" >&2
    exit 1
    ;;
esac
case "$(uname -m)" in
  x86_64|amd64) host_arch="x86_64" ;;
  arm64|aarch64) host_arch="aarch64" ;;
  *) host_arch="$(uname -m)" ;;
esac

host_name="zylra-host"
[[ "$host_os" == "windows" ]] && host_name="zylra-host.exe"
host_bin="${CARGO_TARGET_DIR:-$host_dir/target}/release/$host_name"
if [[ ! -f "$host_bin" ]]; then
  echo "missing $host_bin; run without --skip-build" >&2
  exit 1
fi
cp "$host_bin" "$out/zylra-host-$host_os-$host_arch"
chmod +x "$out/zylra-host-$host_os-$host_arch"

if [[ -d "$policy_dir" ]]; then
  rm -rf "$out/policy"
  cp -R "$policy_dir" "$out/policy"
fi

run_check() {
  node "$repo_root/scripts/check-extension-release.mjs" "$@"
}

packed_crx=0
if [[ $pack_crx -eq 1 ]]; then
  key_file="$extension_dir/keys/zylra.pem"
  if [[ ! -f "$key_file" ]]; then
    echo "extension/keys/zylra.pem is missing; cannot pack a signed .crx." >&2
    echo "Manual step: export the extension private key from the original key pair as" >&2
    echo "  extension/keys/zylra.pem (PKCS#8, kept out of git), then re-run:" >&2
    echo "  ./scripts/package-extension.sh --release" >&2
    if [[ $release_mode -eq 1 ]]; then
      exit 1
    fi
    echo "Plain build continues; updates.xml was not touched." >&2
  else
    chromium=""
    for candidate in google-chrome google-chrome-stable chromium chromium-browser brave-browser microsoft-edge; do
      if command -v "$candidate" >/dev/null 2>&1; then
        chromium="$candidate"
        break
      fi
    done
    if [[ -z "$chromium" ]]; then
      echo "No Chromium binary found; cannot pack the .crx. Run this on a machine with Chrome installed." >&2
      if [[ $release_mode -eq 1 ]]; then
        exit 1
      fi
    else
      stage="$(mktemp -d)"
      cp -R "$extension_dir/.output/chrome-mv3" "$stage/zylra-extension"
      if "$chromium" --pack-extension="$stage/zylra-extension" \
        --pack-extension-key="$key_file" \
        --no-message-box >/dev/null 2>&1 && [[ -f "$stage/zylra-extension.crx" ]]; then
        cp "$stage/zylra-extension.crx" "$out/zylra-extension-$version.crx"
        packed_crx=1
        echo "Packed signed CRX: zylra-extension-$version.crx"
      else
        echo "Chromium refused to pack the CRX; skip it or pack on a desktop session." >&2
        if [[ $release_mode -eq 1 ]]; then
          rm -rf "$stage"
          exit 1
        fi
      fi
      rm -rf "$stage"
    fi
  fi
fi

if [[ $release_mode -eq 1 ]]; then
  if [[ $packed_crx -ne 1 ]]; then
    echo "release mode needs a freshly packed CRX; update manifests were not moved." >&2
    exit 1
  fi
  # Verify the CRX3 header carries the pinned public key before publishing.
  cp "$out/zylra-extension-$version.crx" "$repo_root/docs/extension/zylra-extension-$version.crx"
  if ! node -e '
    const fs = require("node:fs");
    const path = process.argv[1];
    const rel = JSON.parse(fs.readFileSync(process.argv[2], "utf8"));
    rel.published = process.argv[3];
    fs.writeFileSync(process.argv[2], JSON.stringify(rel, null, 2) + "\n");
  ' "$out/zylra-extension-$version.crx" "$release_file" "$version"; then
    echo "could not update extension/release.json" >&2
    exit 1
  fi
  if ! run_check --write-updates; then
    echo "CRX verification failed; restore extension/release.json and update manifests before retrying." >&2
    exit 1
  fi
fi

if ! run_check; then
  exit 1
fi

cat >"$out/README.txt" <<TXT
Zylra browser extension $version
==============================

zylra-extension-$version-chrome.zip    Chromium: Chrome, Edge, Brave, Opera, Vivaldi
zylra-extension-$version-firefox.zip   Firefox 121+
zylra-host-$host_os-$host_arch         Native messaging host for this platform
policy/                                Managed-deployment templates

Individual install
------------------
1. Extract the Chromium zip into a folder that will stay put.
2. Open chrome://extensions, enable Developer mode, choose "Load unpacked",
   and select that folder.
3. Open Zylra → Extension (sidebar) → "Install bridge".
   The app copies zylra-host into its own data folder and registers it with
   every browser it finds. No terminal and no administrator rights.

Firefox: about:debugging#/runtime/this-firefox → "Load Temporary Add-on" →
select manifest.json inside the extracted Firefox zip. Temporary add-ons are
removed when Firefox exits; a permanent install needs a signed XPI.

Command line alternative
------------------------
Copy zylra-host-$host_os-$host_arch somewhere permanent, then run
native-host/install.sh (Linux/macOS) or native-host/install.ps1 (Windows) from
the source tree, or use the in-app button above.

Managed fleets
--------------
See policy/README.md. Nothing here needs the store.
TXT

echo "Writing checksums…"
if command -v sha256sum >/dev/null 2>&1; then
  sum_cmd=(sha256sum)
else
  sum_cmd=(shasum -a 256)
fi
: >"$out/SHA256SUMS.txt"
for artifact in "$out"/*; do
  name="$(basename "$artifact")"
  if [[ -f "$artifact" && "$name" != "SHA256SUMS.txt" ]]; then
    (cd "$out" && "${sum_cmd[@]}" "$name" >>SHA256SUMS.txt)
  fi
done

echo
echo "Artifacts:"
ls -1 "$out"
