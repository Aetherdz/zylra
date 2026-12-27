// Contract tests for extension/lib/protocol.ts against the native host and
// installer sources: protocol.ts currently exports constants only (all other
// exports are types), so the wire contract is asserted at runtime here.
const test = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');
const REPO = path.resolve(ROOT, '..');

const protocol = require('./.out/lib/protocol.js');
const { PROTOCOL_VERSION, PROTOCOL_MIN, HOST_NAME } = protocol;

function read(...parts) {
  return fs.readFileSync(path.join(REPO, ...parts), 'utf8');
}

function capture(source, pattern, label) {
  const match = pattern.exec(source);
  assert.ok(match, `missing ${label}`);
  return match[1];
}

test('protocol exports the expected runtime constants', () => {
  assert.deepEqual(Object.keys(protocol).sort(), ['HOST_NAME', 'PROTOCOL_MIN', 'PROTOCOL_VERSION']);
  assert.equal(PROTOCOL_VERSION, 2);
  assert.equal(PROTOCOL_MIN, 1);
  assert.equal(HOST_NAME, 'com.zylra.bridge');
  assert.ok(Number.isInteger(PROTOCOL_VERSION));
  assert.ok(Number.isInteger(PROTOCOL_MIN));
  assert.ok(PROTOCOL_MIN >= 1);
  assert.ok(PROTOCOL_VERSION >= PROTOCOL_MIN);
});

test('protocol version range matches native-host PROTOCOL_MIN/PROTOCOL_MAX', () => {
  const source = read('native-host', 'src', 'main.rs');
  const hostMin = Number(capture(source, /const PROTOCOL_MIN:\s*u32\s*=\s*(\d+);/, 'native-host PROTOCOL_MIN'));
  const hostMax = Number(capture(source, /const PROTOCOL_MAX:\s*u32\s*=\s*(\d+);/, 'native-host PROTOCOL_MAX'));
  assert.equal(PROTOCOL_MIN, hostMin);
  assert.equal(PROTOCOL_VERSION, hostMax);
  assert.ok(
    PROTOCOL_MIN >= hostMin && PROTOCOL_VERSION <= hostMax,
    `extension protocol ${PROTOCOL_MIN}-${PROTOCOL_VERSION} must fit host ${hostMin}-${hostMax}`,
  );
});

test('HOST_NAME matches native host manifests, installers and app registration', () => {
  const sources = [
    [
      'src-tauri/src/ext_install.rs',
      /pub const HOST_NAME:\s*&str\s*=\s*"([^"]+)";/,
      'ext_install HOST_NAME',
    ],
    ['native-host/install.sh', /^HOST_NAME="([^"]+)"/m, 'install.sh HOST_NAME'],
    ['native-host/install.ps1', /\$HostName\s*=\s*"([^"]+)"/, 'install.ps1 HostName'],
    ['policy/linux-native-host.json', /"name":\s*"([^"]+)"/, 'linux policy name'],
    ['policy/windows-register.ps1', /\$HostName\s*=\s*"([^"]+)"/, 'windows policy HostName'],
  ];
  for (const [file, pattern, label] of sources) {
    const host = capture(read(...file.split('/')), pattern, label);
    assert.equal(host, HOST_NAME, `${file} host name drifted from protocol HOST_NAME`);
  }
});
