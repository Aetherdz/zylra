#!/usr/bin/env node
// Packs a signed CRX3 from a built extension zip and the pinned private key.
//
//   node scripts/pack-crx3.mjs <extension.zip> <key.pem> <out.crx>
//
// The archive is the zip produced for manual "Load unpacked" installs, so the
// CRX and the zip stay byte-identical in content. Signing uses RSA PKCS#1 v1.5
// with SHA-256 over "CRX3 SignedData\0" + uint32le(size) + SignedData + archive,
// exactly as components/crx_file/crx3.proto specifies. It needs no browser.

import { createHash, createPrivateKey, createPublicKey, sign } from "node:crypto";
import { existsSync, readFileSync, writeFileSync } from "node:fs";
import { dirname, join, resolve } from "node:path";
import { fileURLToPath } from "node:url";

const ROOT = join(dirname(fileURLToPath(import.meta.url)), "..");
const PINNED_ID = "ddohmgenibpfpkokfihlndlbdmohchip";
const SIGNATURE_CONTEXT = Buffer.from("CRX3 SignedData\x00", "latin1");

function fail(message) {
  console.error(`pack-crx3: ${message}`);
  process.exit(1);
}

function u32le(value) {
  const out = Buffer.alloc(4);
  out.writeUInt32LE(value);
  return out;
}

function varint(value) {
  const bytes = [];
  let rest = value;
  while (rest >= 0x80) {
    bytes.push((rest % 0x80) | 0x80);
    rest = Math.floor(rest / 0x80);
  }
  bytes.push(rest);
  return Buffer.from(bytes);
}

function bytesField(field, bytes) {
  return Buffer.concat([varint(field * 8 + 2), varint(bytes.length), bytes]);
}

function extensionIdFromSpki(spki) {
  const digest = createHash("sha256").update(spki).digest().subarray(0, 16);
  return [...digest.toString("hex")]
    .map((char) => String.fromCharCode("a".charCodeAt(0) + parseInt(char, 16)))
    .join("");
}

const [zipPath, keyPath, outPath] = process.argv.slice(2);
if (!zipPath || !keyPath || !outPath) {
  fail("usage: pack-crx3.mjs <extension.zip> <key.pem> <out.crx>");
}

const archive = readFileSync(resolve(zipPath));
if (archive.length < 4 || archive.readUInt32LE(0) !== 0x04034b50) {
  fail(`${zipPath} is not a zip archive`);
}
const key = createPrivateKey(readFileSync(resolve(keyPath)));
if (key.asymmetricKeyType !== "rsa") fail(`${keyPath} is not an RSA private key`);
const publicKey = createPublicKey(key).export({ type: "spki", format: "der" });

const identityFile = join(ROOT, "extension/keys/extension-id.json");
if (existsSync(identityFile)) {
  const identity = JSON.parse(readFileSync(identityFile, "utf8"));
  if (identity.id !== PINNED_ID) fail(`extension-id.json id is ${identity.id}, pinned id is ${PINNED_ID}`);
  if (identity.key !== publicKey.toString("base64")) {
    fail("the supplied key does not match extension/keys/extension-id.json");
  }
}
if (extensionIdFromSpki(publicKey) !== PINNED_ID) {
  fail(`public key derives ${extensionIdFromSpki(publicKey)}, not ${PINNED_ID}`);
}

const crxId = createHash("sha256").update(publicKey).digest().subarray(0, 16);
// SignedData { optional bytes crx_id = 1; }
const signedHeaderData = bytesField(1, crxId);
const signedPayload = Buffer.concat([
  SIGNATURE_CONTEXT,
  u32le(signedHeaderData.length),
  signedHeaderData,
  archive,
]);
const signature = sign("sha256", signedPayload, key);
if (signature.length !== 256) fail(`unexpected RSA signature length ${signature.length}`);

// AsymmetricKeyProof { optional bytes public_key = 1; optional bytes signature = 2; }
const rsaProof = Buffer.concat([bytesField(1, publicKey), bytesField(2, signature)]);
// CrxFileHeader { repeated AsymmetricKeyProof sha256_with_rsa = 2;
//                 optional bytes signed_header_data = 10000; }
const header = Buffer.concat([bytesField(2, rsaProof), bytesField(10000, signedHeaderData)]);
const crx = Buffer.concat([Buffer.from("Cr24", "latin1"), u32le(3), u32le(header.length), header, archive]);
writeFileSync(resolve(outPath), crx, { mode: 0o644 });
console.log(`packed ${outPath}: CRX3 ${crx.length} bytes, id ${PINNED_ID}, archive ${archive.length} bytes`);
