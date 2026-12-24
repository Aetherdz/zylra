// Unit tests for extension/lib/autoconnect.ts (background passive auto-connect).
const test = require('node:test');
const assert = require('node:assert/strict');

const { createAutoConnect, statusEqual } = require('./.out/lib/autoconnect.js');

function payload(overrides = {}) {
  return {
    connected: false,
    hostPresent: true,
    appRunning: false,
    hostMissing: false,
    hostVersion: '',
    appVersion: '',
    protocol: null,
    lastError: '',
    hostForbidden: false,
    appStarting: false,
    hostFailure: null,
    ...overrides,
  };
}

test('statusEqual compares observable fields, including protocol and failure', () => {
  const base = payload({ connected: true, protocol: { min: 1, max: 1 } });
  assert.equal(statusEqual(base, { ...base, protocol: { min: 1, max: 1 } }), true);
  assert.equal(statusEqual(base, { ...base, protocol: { min: 1, max: 2 } }), false);
  assert.equal(statusEqual(base, { ...base, hostFailure: 'unknown' }), false);
  assert.equal(statusEqual(base, { ...base, appStarting: true }), false);
  assert.equal(statusEqual(null, base), false);
  assert.equal(statusEqual(null, null), true);
});

test('autoConnect runs a passive hello and publishes only when status changes', async () => {
  let current = payload();
  let published = null;
  let passiveCalls = 0;
  let publishCalls = 0;
  const autoConnect = createAutoConnect({
    readyPassive: async () => {
      passiveCalls += 1;
    },
    snapshot: () => current,
    lastPublished: () => published,
    publish: (next) => {
      publishCalls += 1;
      published = next;
    },
  });

  // First run: status differs from "nothing published yet".
  const first = await autoConnect();
  assert.equal(passiveCalls, 1);
  assert.equal(publishCalls, 1);
  assert.equal(first, current);

  // Second run with identical status stays quiet.
  const second = await autoConnect();
  assert.equal(passiveCalls, 2);
  assert.equal(publishCalls, 1);
  assert.equal(second, null);

  // Passive discovery of a running app publishes once.
  current = payload({
    connected: true,
    appRunning: true,
    hostVersion: '1.0.3',
    appVersion: '0.5.4',
    protocol: { min: 1, max: 1 },
  });
  const third = await autoConnect();
  assert.equal(publishCalls, 2);
  assert.equal(third.connected, true);
  assert.equal(third.appRunning, true);
  assert.equal(published, current);

  const fourth = await autoConnect();
  assert.equal(publishCalls, 2);
  assert.equal(fourth, null);
});

test('autoConnect swallows passive failures and publishes the classified status', async () => {
  const current = payload({
    hostPresent: false,
    hostMissing: true,
    hostFailure: 'missing',
    lastError: 'Specified native messaging host not found.',
  });
  let published = null;
  let publishCalls = 0;
  const autoConnect = createAutoConnect({
    readyPassive: async () => {
      throw new Error('Specified native messaging host not found.');
    },
    snapshot: () => current,
    lastPublished: () => published,
    publish: (next) => {
      publishCalls += 1;
      published = next;
    },
  });

  const result = await autoConnect();
  assert.equal(publishCalls, 1);
  assert.equal(result.hostFailure, 'missing');
  assert.equal(published.hostMissing, true);
});

test('autoConnect coalesces concurrent triggers into one passive handshake', async () => {
  let release;
  const gate = new Promise((resolve) => {
    release = resolve;
  });
  let passiveCalls = 0;
  let current = payload();
  let published = null;
  const autoConnect = createAutoConnect({
    readyPassive: async () => {
      passiveCalls += 1;
      await gate;
      current = payload({ connected: true, appRunning: true });
    },
    snapshot: () => current,
    lastPublished: () => published,
    publish: (next) => {
      published = next;
    },
  });

  const first = autoConnect();
  const second = autoConnect();
  assert.equal(first, second);
  assert.equal(passiveCalls, 1);
  release();
  await Promise.all([first, second]);
  assert.equal(published.connected, true);
  assert.equal(published.appRunning, true);
});
