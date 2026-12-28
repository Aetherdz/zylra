#!/usr/bin/env node
// Release consistency check for the browser extension.
//
//   node scripts/check-extension-release.mjs        validate the release state
//   node scripts/check-extension-release.mjs --write-updates
//       rewrite docs/extension/updates.xml and policy/updates.xml from
//       extension/release.json, but only when a signed CRX for the published
//       version exists and its CRX3 header carries the pinned public key.
//
// One version file (extension/release.json) holds two fields:
//   source    — the version built from extension/package.json
//   published — the version the two update manifests advertise
// source may run ahead of published until the owner signs a CRX.

import { createHash, verify as verifySignature } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const PINNED_ID = "dhfhlcilgilbljmnfnoikfedcnmgopmn";
// The Edge Add-ons listing is a separate store item; native host manifests
// must allow it beside the pinned id.
const EDGE_ADDONS_ID = "copoalgejiimjkgkfbomhcmlpjkipobb";
const SEMVER = /^(\d+)\.(\d+)\.(\d+)$/;

function fail(message) {
  console.error(`release check: ${message}`);
  process.exit(1);
}

function semver(value, label) {
  const match = SEMVER.exec(String(value));
  if (!match) fail(`${label} is not a dotted version: ${value}`);
  return match.slice(1).map(Number);
}

function compare(left, right) {
  for (let index = 0; index < 3; index += 1) {
    if (left[index] !== right[index]) return left[index] - right[index];
  }
  return 0;
}

function extensionIdFromKey(keyBase64) {
  const digest = createHash("sha256")
    .update(Buffer.from(keyBase64, "base64"))
    .digest()
    .subarray(0, 16);
  // Chromium maps hex nibbles 0-9a-f to a-p.
  return [...digest.toString("hex")]
    .map((char) => String.fromCharCode("a".charCodeAt(0) + parseInt(char, 16)))
    .join("");
}

function readVarint(buffer, offset) {
  let result = 0;
  let shift = 0;
  for (;;) {
    if (offset >= buffer.length) throw new Error("truncated protobuf varint");
    const byte = buffer[offset];
    offset += 1;
    result += (byte & 0x7f) * 2 ** shift;
    if ((byte & 0x80) === 0) return [result, offset];
    shift += 7;
  }
}

function protobufFields(buffer) {
  const fields = [];
  let offset = 0;
  while (offset < buffer.length) {
    let tag;
    [tag, offset] = readVarint(buffer, offset);
    const field = Math.floor(tag / 8);
    const wire = tag & 7;
    if (wire === 2) {
      let length;
      [length, offset] = readVarint(buffer, offset);
      if (offset + length > buffer.length) throw new Error("truncated protobuf field");
      fields.push([field, buffer.subarray(offset, offset + length)]);
      offset += length;
    } else if (wire === 0) {
      let value;
      [value, offset] = readVarint(buffer, offset);
      fields.push([field, value]);
    } else {
      throw new Error(`unsupported protobuf wire type ${wire}`);
    }
  }
  return fields;
}

// CRX3: "Cr24", u32 LE version 3, u32 LE header length, CrxFileHeader protobuf.
// field 10000 = signed_header_data, inside it field 1 = crx_id (16 bytes).
// field 2/3 = sha256_with_rsa / sha256_with_ecdsa proofs, inside field 1 = key.
function inspectCrx(path) {
  if (!existsSync(path)) return null;
  const buffer = readFileSync(path);
  if (buffer.length < 12 || buffer.subarray(0, 4).toString("latin1") !== "Cr24") {
    fail(`${path}: not a CRX file (missing Cr24 magic)`);
  }
  const version = buffer.readUInt32LE(4);
  if (version !== 3) fail(`${path}: unsupported CRX version ${version}`);
  const headerLength = buffer.readUInt32LE(8);
  const headerEnd = 12 + headerLength;
  if (headerEnd > buffer.length) fail(`${path}: truncated CRX header`);
  const header = protobufFields(buffer.subarray(12, headerEnd));
  const archive = buffer.subarray(headerEnd);
  if (archive.length < 4 || archive.readUInt32LE(0) !== 0x04034b50) {
    fail(`${path}: CRX payload is not a zip archive`);
  }
  let signedHeader = null;
  let crxId = null;
  const keyHashes = [];
  const rsaProofs = [];
  for (const [field, value] of header) {
    if (field === 10000 && Buffer.isBuffer(value)) {
      signedHeader = value;
      const signed = protobufFields(value);
      const idField = signed.find(([name]) => name === 1);
      if (idField && Buffer.isBuffer(idField[1])) crxId = idField[1];
    }
    if ((field === 2 || field === 3) && Buffer.isBuffer(value)) {
      const proof = protobufFields(value);
      const keyField = proof.find(([name]) => name === 1);
      const signatureField = proof.find(([name]) => name === 2);
      if (keyField && Buffer.isBuffer(keyField[1])) {
        keyHashes.push(
          createHash("sha256").update(keyField[1]).digest(),
        );
        if (
          field === 2 &&
          signatureField &&
          Buffer.isBuffer(signatureField[1])
        ) {
          rsaProofs.push({ publicKey: keyField[1], signature: signatureField[1] });
        }
      }
    }
  }
  if (!signedHeader || !crxId || crxId.length !== 16) {
    fail(`${path}: CRX3 header has no crx_id`);
  }
  const size = Buffer.alloc(4);
  size.writeUInt32LE(signedHeader.length);
  const signedPayload = Buffer.concat([
    Buffer.from("CRX3 SignedData\x00", "latin1"),
    size,
    signedHeader,
    archive,
  ]);
  const validProofHashes = [];
  for (const { publicKey, signature } of rsaProofs) {
    try {
      const valid = verifySignature(
        "sha256",
        signedPayload,
        { key: publicKey, format: "der", type: "spki" },
        signature,
      );
      if (valid) validProofHashes.push(createHash("sha256").update(publicKey).digest());
    } catch {
      // A malformed proof is simply not a valid one.
    }
  }
  if (validProofHashes.length === 0) {
    fail(`${path}: CRX3 RSA signature does not verify`);
  }
  return { path, buffer, crxId, keyHashes: validProofHashes };
}

function expectedIdBytes(keyBase64) {
  return createHash("sha256")
    .update(Buffer.from(keyBase64, "base64"))
    .digest()
    .subarray(0, 16);
}

function verifyCrxForPin(crx) {
  const identity = JSON.parse(
    readFileSync(join(ROOT, "extension/keys/extension-id.json"), "utf8"),
  );
  if (identity.id !== PINNED_ID) {
    fail(`extension-id.json id is ${identity.id}, pinned id is ${PINNED_ID}`);
  }
  const derived = extensionIdFromKey(identity.key);
  if (derived !== PINNED_ID) {
    fail(`extension public key derives id ${derived}, not ${PINNED_ID}`);
  }
  const expected = expectedIdBytes(identity.key);
  if (!crx.crxId.equals(expected)) {
    fail(
      `${crx.path}: CRX3 header crx_id ${crx.crxId.toString("hex")} does not match the pinned public key (${expected.toString("hex")})`,
    );
  }
  if (crx.keyHashes.length === 0) fail(`${crx.path}: CRX3 header has no public key proof`);
  if (!crx.keyHashes.some((hash) => hash.subarray(0, 16).equals(expected))) {
    fail(`${crx.path}: CRX3 proof key does not match the pinned public key`);
  }
}

function readRelease() {
  const file = join(ROOT, "extension/release.json");
  if (!existsSync(file)) fail("extension/release.json is missing");
  const raw = JSON.parse(readFileSync(file, "utf8"));
  const source = String(raw.source ?? "");
  const published = String(raw.published ?? "");
  const sourceParts = semver(source, "release.json source");
  const publishedParts = semver(published, "release.json published");
  if (compare(publishedParts, sourceParts) > 0) {
    fail(`published ${published} is ahead of source ${source}`);
  }
  const pkg = JSON.parse(readFileSync(join(ROOT, "extension/package.json"), "utf8"));
  if (pkg.version !== source) {
    fail(`extension/package.json version ${pkg.version} != release.json source ${source}`);
  }
  return { source, published };
}

function updateManifestPath(name) {
  return join(ROOT, name);
}

function expectedCodebase(version) {
  return `https://zylra.aether-dz.cv/extension/zylra-extension-${version}.crx`;
}

function renderUpdatesXml(version) {
  return `<?xml version='1.0' encoding='UTF-8'?>
<!-- Chromium/Edge self-hosted update manifest. Generated from
     extension/release.json; appid is the pinned extension id (renewed in
     extension 1.0.6). Served from https://zylra.aether-dz.cv/extension/. -->
<gupdate xmlns='http://www.google.com/update2/response' protocol='2.0'>
  <app appid='${PINNED_ID}'>
    <updatecheck
      codebase='${expectedCodebase(version)}'
      version='${version}' />
  </app>
</gupdate>
`;
}

function parseUpdatesXml(text, label) {
  const update = /<updatecheck\b[\s\S]*?\/?>/.exec(text)?.[0] ?? "";
  const appid = /<app\b[^>]*\bappid='([^']+)'/.exec(text)?.[1];
  const codebase = /codebase='([^']+)'/.exec(update)?.[1];
  const version = /version='([^']+)'/.exec(update)?.[1];
  if (!appid || !codebase || !version) fail(`${label}: incomplete update manifest`);
  return { appid, codebase, version };
}

function validate(release) {
  const { source, published } = release;
  const updateNames = [
    "docs/extension/updates.xml",
    "policy/updates.xml",
    "website/public/extension/updates.xml",
  ];
  const updates = updateNames.map((name) => [
    name,
    parseUpdatesXml(readFileSync(join(ROOT, name), "utf8"), name),
  ]);
  for (const [label, manifest] of updates) {
    if (manifest.appid !== PINNED_ID) fail(`${label}: appid ${manifest.appid} != ${PINNED_ID}`);
    if (manifest.version !== published) {
      fail(`${label}: advertises ${manifest.version}, release.json published is ${published}`);
    }
    if (manifest.codebase !== expectedCodebase(published)) {
      fail(`${label}: codebase ${manifest.codebase} != ${expectedCodebase(published)}`);
    }
  }
  for (const [label, manifest] of updates.slice(1)) {
    if (manifest.version !== updates[0][1].version || manifest.codebase !== updates[0][1].codebase) {
      fail(`${label} disagrees with docs/extension/updates.xml`);
    }
  }

  // Artifacts for both the published CRX and the built source zips.
  for (const dir of ["docs/extension", "website/public/extension"]) {
    const crxPath = join(ROOT, `${dir}/zylra-extension-${published}.crx`);
    const crx = inspectCrx(crxPath);
    if (!crx) fail(`${dir}/zylra-extension-${published}.crx is missing`);
    verifyCrxForPin(crx);
  }

  for (const target of ["chrome", "firefox"]) {
    for (const dir of ["docs/extension", "website/public/extension"]) {
      const zip = join(ROOT, `${dir}/zylra-extension-${source}-${target}.zip`);
      if (!existsSync(zip)) {
        fail(`${dir}/zylra-extension-${source}-${target}.zip is missing for source ${source}`);
      }
    }
  }
  const websiteSource = readFileSync(join(ROOT, "website/src/App.tsx"), "utf8");
  for (const target of ["chrome", "firefox"]) {
    const fallback = `zylra-extension-${published}-${target}.zip`;
    if (!websiteSource.includes(fallback)) {
      fail(`website/src/App.tsx fallback does not reference ${fallback}`);
    }
  }

  // No placeholder hosts in managed templates or docs.
  for (const file of [
    "policy/firefox-policies.json",
    "policy/windows-register.ps1",
    "policy/chromium-policy.json",
    "policy/linux-native-host.json",
    "docs/extension/install-windows.ps1",
    "docs/extension/install-linux.sh",
    "docs/extension/install-macos.sh",
  ]) {
    const text = readFileSync(join(ROOT, file), "utf8");
    if (/REPLACE-WITH-YOUR-HOST|example\.com|<your[ -]?host>/i.test(text)) {
      fail(`${file} still contains a placeholder URL`);
    }
  }
  const policyText = readFileSync(join(ROOT, "policy/firefox-policies.json"), "utf8");
  const firefoxPolicy = JSON.parse(policyText);
  const settings = firefoxPolicy?.policies?.ExtensionSettings?.["zylra@zylra.app"];
  if (settings?.installation_mode === "force_installed") {
    fail("policy/firefox-policies.json forces an XPI install; Firefox stays manual until AMO signing exists");
  }
  for (const [label, manifest] of updates) {
    if (/REPLACE-WITH-YOUR-HOST/i.test(manifest.codebase)) fail(`${label}: placeholder URL`);
  }

  // D14: the registration paths and policy templates must agree on the id,
  // host name and update URL, not just on the version.
  const identityFiles = [
    "src-tauri/src/ext_install.rs",
    "policy/windows-register.ps1",
    "docs/extension/install-windows.ps1",
    "docs/extension/install-linux.sh",
    "docs/extension/install-macos.sh",
    "policy/chromium-policy.json",
    "policy/linux-native-host.json",
  ];
  for (const file of identityFiles) {
    const text = readFileSync(join(ROOT, file), "utf8");
    const id = file === "policy/linux-native-host.json"
      ? text.includes(`chrome-extension://${PINNED_ID}/`)
      : text.includes(PINNED_ID);
    if (!id) fail(`${file} no longer mentions the pinned id ${PINNED_ID}`);
    if (file.startsWith("src-tauri/") || file.includes("windows-register") || file.includes("linux-native-host")) {
      if (!text.includes("com.zylra.bridge")) fail(`${file} no longer mentions com.zylra.bridge`);
    }
  }
  for (const file of [
    "src-tauri/src/ext_install.rs",
    "policy/windows-register.ps1",
    "policy/linux-native-host.json",
    "native-host/install.sh",
    "native-host/install.ps1",
  ]) {
    const text = readFileSync(join(ROOT, file), "utf8");
    if (!text.includes(EDGE_ADDONS_ID)) {
      fail(`${file} no longer allows the Edge Add-ons id ${EDGE_ADDONS_ID}`);
    }
  }
  for (const file of [
    "policy/chromium-policy.json",
    "docs/extension/install-windows.ps1",
    "docs/extension/install-linux.sh",
    "docs/extension/install-macos.sh",
  ]) {
    const text = readFileSync(join(ROOT, file), "utf8");
    if (!text.includes("https://zylra.aether-dz.cv/extension/updates.xml")) {
      fail(`${file} does not point at the published updates.xml URL`);
    }
  }
  const hostCargo = readFileSync(join(ROOT, "native-host/Cargo.toml"), "utf8");
  const hostVersion = /version\s*=\s*"([^"]+)"/.exec(hostCargo)?.[1];
  if (!hostVersion) fail("native-host/Cargo.toml has no version");

  console.log(
    `release check passed: source ${source}, published ${published}, host ${hostVersion}, CRX id matches`,
  );
}

function writeUpdates(release) {
  const { source, published } = release;
  if (published !== source) {
    fail(`cannot write update manifests: published ${published} != source ${source}; sign and publish ${source} first`);
  }
  const crxPath = join(ROOT, `docs/extension/zylra-extension-${published}.crx`);
  const crx = inspectCrx(crxPath);
  if (!crx) fail(`cannot move updates.xml without ${crxPath}`);
  verifyCrxForPin(crx);
  for (const name of [
    "docs/extension/updates.xml",
    "policy/updates.xml",
    "website/public/extension/updates.xml",
  ]) {
    writeFileSync(updateManifestPath(name), renderUpdatesXml(published));
  }
  console.log(`update manifests now advertise ${published}`);
}

const args = process.argv.slice(2);
const release = readRelease();
if (args.includes("--write-updates")) {
  writeUpdates(release);
  validate(readRelease());
} else {
  validate(release);
}
