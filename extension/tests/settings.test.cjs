// Unit tests for extension/lib/settings.ts: defaults, stored merge,
// sanitization of persisted capture fields, storage failure fallback and save.
const test = require('node:test');
const assert = require('node:assert/strict');

let store = {};
let getImpl = null;
let setImpl = null;
const readKeys = [];
const writes = [];

const browser = {
  runtime: { id: 'settings-test' },
  storage: {
    local: {
      async get(key) {
        readKeys.push(key);
        if (getImpl) return getImpl(key);
        return key in store ? { [key]: store[key] } : {};
      },
      async set(items) {
        writes.push(items);
        if (setImpl) return setImpl(items);
        Object.assign(store, items);
      },
    },
  },
};
globalThis.browser = browser;

const settings = require('./.out/lib/settings.js');
const { DEFAULTS, PRESET_OPTIONS, getSettings, saveSettings, isPreset } = settings;

function reset(initial = {}) {
  store = { ...initial };
  getImpl = null;
  setImpl = null;
  readKeys.length = 0;
  writes.length = 0;
}

test('DEFAULTS, PRESET_OPTIONS and isPreset match the engine presets', () => {
  assert.deepEqual(DEFAULTS, {
    defaultPreset: 'best',
    defaultPlaylist: 'item',
    notifyOnComplete: true,
    language: 'auto',
    captureEnabled: false,
    capturePaused: false,
    captureMinSizeMb: 1,
    captureExclusions: [],
  });
  assert.deepEqual(
    PRESET_OPTIONS.map((option) => option.value),
    ['best', '1080p', '720p', 'audio_mp3', 'audio_flac'],
  );
  for (const option of PRESET_OPTIONS) {
    assert.equal(typeof option.labelKey, 'string');
    assert.ok(option.labelKey.length > 0);
    assert.equal(isPreset(option.value), true, option.value);
  }
  for (const value of ['', 'BEST', '4k', 'audio', 'best ', '1080p ', 'audio_ogg']) {
    assert.equal(isPreset(value), false, JSON.stringify(value));
  }
});

test('getSettings returns a fresh copy of DEFAULTS when storage is empty', async () => {
  reset();
  const first = await getSettings();
  assert.deepEqual(first, DEFAULTS);
  assert.deepEqual(readKeys, ['settings']);
  assert.notEqual(first, DEFAULTS);
  assert.notEqual(first.captureExclusions, DEFAULTS.captureExclusions);

  first.captureExclusions.push('mutated.example');
  first.defaultPreset = '720p';
  assert.deepEqual(DEFAULTS.captureExclusions, []);
  assert.equal(DEFAULTS.defaultPreset, 'best');

  const second = await getSettings();
  assert.deepEqual(second, DEFAULTS);
});

test('getSettings merges valid stored settings over defaults', async () => {
  reset({
    settings: {
      defaultPreset: '1080p',
      defaultPlaylist: 'all',
      notifyOnComplete: false,
      language: 'ar',
      captureEnabled: true,
      capturePaused: true,
      captureMinSizeMb: 0,
      captureExclusions: ['example.com', '*.cdn.test'],
    },
  });
  assert.deepEqual(await getSettings(), {
    defaultPreset: '1080p',
    defaultPlaylist: 'all',
    notifyOnComplete: false,
    language: 'ar',
    captureEnabled: true,
    capturePaused: true,
    captureMinSizeMb: 0,
    captureExclusions: ['example.com', '*.cdn.test'],
  });
});

test('getSettings sanitizes invalid stored capture fields', async () => {
  for (const bad of ['yes', 1, 0, null, undefined, {}]) {
    reset({ settings: { captureEnabled: bad, capturePaused: bad } });
    const result = await getSettings();
    assert.equal(result.captureEnabled, false, `captureEnabled=${JSON.stringify(bad)}`);
    assert.equal(result.capturePaused, false, `capturePaused=${JSON.stringify(bad)}`);
  }

  for (const bad of [-1, -0.001, NaN, Infinity, -Infinity, '2', null, undefined, {}, []]) {
    reset({ settings: { captureMinSizeMb: bad } });
    const result = await getSettings();
    assert.equal(result.captureMinSizeMb, 1, `captureMinSizeMb=${String(bad)}`);
  }
  for (const good of [0, 0.5, 2.5, 102400]) {
    reset({ settings: { captureMinSizeMb: good } });
    assert.equal((await getSettings()).captureMinSizeMb, good);
  }

  for (const bad of ['example.com', {}, null, 5, [1], ['ok', 2], [null], [{ host: 'a' }]]) {
    reset({ settings: { captureExclusions: bad } });
    const result = await getSettings();
    assert.deepEqual(result.captureExclusions, [], `captureExclusions=${JSON.stringify(bad)}`);
    assert.notEqual(result.captureExclusions, DEFAULTS.captureExclusions);
  }

  reset({ settings: { captureExclusions: ['a.test', ' b.test '] } });
  const valid = await getSettings();
  assert.deepEqual(valid.captureExclusions, ['a.test', ' b.test ']);
  valid.captureExclusions.push('c.test');
  assert.deepEqual(store.settings.captureExclusions, ['a.test', ' b.test ']);
});

test('getSettings falls back to defaults when storage fails or returns nothing', async () => {
  for (const raw of [null, undefined, {}, { settings: null }, { settings: undefined }]) {
    reset();
    getImpl = async () => raw;
    const result = await getSettings();
    assert.deepEqual(result, DEFAULTS, `stored=${JSON.stringify(raw)}`);
    assert.notEqual(result, DEFAULTS);
  }

  reset();
  getImpl = async () => {
    throw new Error('storage unavailable');
  };
  const fallback = await getSettings();
  assert.deepEqual(fallback, DEFAULTS);
  assert.notEqual(fallback, DEFAULTS);
});

test('saveSettings merges the patch over stored settings and persists it', async () => {
  reset({
    settings: {
      defaultPreset: '720p',
      notifyOnComplete: false,
      captureExclusions: ['existing.test'],
    },
  });
  const first = await saveSettings({ language: 'fr' });
  assert.deepEqual(first, {
    ...DEFAULTS,
    defaultPreset: '720p',
    notifyOnComplete: false,
    captureExclusions: ['existing.test'],
    language: 'fr',
  });
  assert.equal(writes.length, 1);
  assert.deepEqual(writes[0], { settings: first });
  assert.deepEqual(store.settings, first);

  const second = await saveSettings({ captureMinSizeMb: 0, capturePaused: true });
  assert.deepEqual(second, { ...first, captureMinSizeMb: 0, capturePaused: true });
  assert.equal(writes.length, 2);
  assert.deepEqual(writes[1], { settings: second });
  assert.deepEqual(store.settings, second);
});

test('saveSettings starts from defaults when storage cannot be read', async () => {
  reset();
  getImpl = async () => {
    throw new Error('read failed');
  };
  const next = await saveSettings({ defaultPlaylist: 'all' });
  assert.deepEqual(next, { ...DEFAULTS, defaultPlaylist: 'all' });
  assert.deepEqual(store.settings, next);
});

test('saveSettings propagates storage write failures', async () => {
  reset();
  setImpl = async () => {
    throw new Error('write failed');
  };
  await assert.rejects(() => saveSettings({ language: 'ru' }), /write failed/);
});
