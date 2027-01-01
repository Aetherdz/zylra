// Integration tests for extension/entrypoints/background.ts against a mocked
// browser API and a fake native-messaging port, plus static contract tests for
// the BackgroundRequest union in extension/lib/messages.ts.
const { before, test } = require('node:test');
const assert = require('node:assert/strict');
const fs = require('node:fs');
const path = require('node:path');

const ROOT = path.resolve(__dirname, '..');

const listeners = {
  message: [],
  installed: [],
  startup: [],
  alarm: [],
  menuClick: [],
  command: [],
  permissionsAdded: [],
  downloadCreated: [],
};

const localStore = {};
const sessionStore = {};
const broadcasts = [];
const notifications = [];
const menus = [];
const liveMenuIds = new Set();
const duplicateMenuIds = [];
const alarmsCreated = [];
const canceled = [];
const erased = [];
const openedTabs = [];
const scriptingCalls = [];
let scriptingImpl = async () => [];
let cookieList = [];
let currentTabs = [];
let connectNativeImpl = () => {
  throw new Error('Specified native messaging host not found.');
};

const browser = {
  runtime: {
    id: 'test-extension',
    lastError: undefined,
    getManifest: () => ({ version: '1.0.6' }),
    getURL: (pathname) => `chrome-extension://test-extension${pathname}`,
    connectNative: (name) => connectNativeImpl(name),
    sendMessage: async (message) => {
      broadcasts.push(message);
    },
    onMessage: { addListener: (fn) => listeners.message.push(fn) },
    onInstalled: { addListener: (fn) => listeners.installed.push(fn) },
    onStartup: { addListener: (fn) => listeners.startup.push(fn) },
  },
  storage: {
    local: {
      async get(key) {
        return key in localStore ? { [key]: localStore[key] } : {};
      },
      async set(items) {
        Object.assign(localStore, items);
      },
    },
    session: {
      async get(key) {
        return key in sessionStore ? { [key]: sessionStore[key] } : {};
      },
      async set(items) {
        Object.assign(sessionStore, items);
      },
    },
  },
  i18n: { getUILanguage: () => 'en' },
  notifications: {
    async create(...args) {
      notifications.push(args.length === 2 ? { id: args[0], ...args[1] } : args[0]);
    },
  },
  contextMenus: {
    async removeAll() {
      // Chrome's removeAll is async; the yield is what lets concurrent
      // buildMenus() calls interleave when nothing serializes them.
      await Promise.resolve();
      liveMenuIds.clear();
      menus.length = 0;
    },
    create(options) {
      if (options.id !== undefined && liveMenuIds.has(options.id)) {
        duplicateMenuIds.push(options.id);
        return;
      }
      if (options.id !== undefined) liveMenuIds.add(options.id);
      menus.push(options);
    },
    onClicked: { addListener: (fn) => listeners.menuClick.push(fn) },
  },
  alarms: {
    async getAll() {
      return alarmsCreated.map((alarm) => ({ name: alarm.name }));
    },
    async create(name, info) {
      alarmsCreated.push({ name, ...info });
    },
    onAlarm: { addListener: (fn) => listeners.alarm.push(fn) },
  },
  permissions: { onAdded: { addListener: (fn) => listeners.permissionsAdded.push(fn) } },
  downloads: {
    onCreated: { addListener: (fn) => listeners.downloadCreated.push(fn) },
    async cancel(id) {
      canceled.push(id);
    },
    async erase(query) {
      erased.push(query);
    },
  },
  cookies: {
    async getAll() {
      return cookieList;
    },
  },
  tabs: {
    async create(options) {
      openedTabs.push(options);
    },
    async query() {
      return currentTabs;
    },
  },
  commands: { onCommand: { addListener: (fn) => listeners.command.push(fn) } },
  scripting: {
    async executeScript(injection) {
      scriptingCalls.push(injection);
      return scriptingImpl(injection);
    },
  },
};

globalThis.browser = browser;
Object.defineProperty(globalThis, 'navigator', {
  value: { userAgent: 'TestBrowser/1.0', language: 'en-US' },
  configurable: true,
  writable: true,
});

const background = require('./.out/entrypoints/background.js').default;
const { native } = require('./.out/lib/native.js');
const { t } = require('./.out/lib/i18n.js');

const tick = () => new Promise((resolve) => setImmediate(resolve));

async function waitFor(predicate, label, tries = 200) {
  for (let index = 0; index < tries; index += 1) {
    if (predicate()) return;
    await tick();
  }
  throw new Error(`timed out waiting for ${label}`);
}

async function settle(turns = 10) {
  for (let index = 0; index < turns; index += 1) await tick();
}

function makePort(responder) {
  const messageListeners = [];
  const disconnectListeners = [];
  const port = {
    posted: [],
    onMessage: { addListener: (fn) => messageListeners.push(fn) },
    onDisconnect: { addListener: (fn) => disconnectListeners.push(fn) },
    disconnected: false,
    postMessage(msg) {
      port.posted.push(msg);
      if (responder) responder(msg, port);
    },
    disconnect() {
      port.disconnected = true;
    },
    emit(msg) {
      for (const fn of messageListeners) fn(msg);
    },
    fireDisconnect() {
      for (const fn of disconnectListeners) fn();
    },
  };
  return port;
}

function respond(port, msg, payload) {
  port.emit({ v: 1, type: msg.type, id: msg.id, payload });
}

function errorEnvelope(port, msg, code, message) {
  port.emit({ v: 1, type: 'error', id: msg.id, payload: { code, message } });
}

const HELLO_ACK = {
  appVersion: '0.5.4',
  protocol: { min: 1, max: 2 },
  appRunning: true,
  hostVersion: '1.0.3',
};

function connectedPort(handlers = {}, hello = {}) {
  return makePort((msg, port) => {
    if (msg.type === 'hello') {
      respond(port, msg, { ...HELLO_ACK, ...hello });
      return;
    }
    const handler = handlers[msg.type];
    if (handler) handler(msg, port);
  });
}

function usePort(port) {
  connectNativeImpl = () => port;
  native.drop();
  return port;
}

function resetState() {
  for (const key of Object.keys(localStore)) delete localStore[key];
  for (const key of Object.keys(sessionStore)) delete sessionStore[key];
  broadcasts.length = 0;
  notifications.length = 0;
  menus.length = 0;
  duplicateMenuIds.length = 0;
  alarmsCreated.length = 0;
  canceled.length = 0;
  erased.length = 0;
  openedTabs.length = 0;
  scriptingCalls.length = 0;
  scriptingImpl = async () => [];
  cookieList = [];
  currentTabs = [];
  connectNativeImpl = () => {
    throw new Error('Specified native messaging host not found.');
  };
  native.drop();
}

function request(method, params) {
  return {
    scope: 'zylra',
    kind: 'request',
    method,
    ...(params === undefined ? {} : { params }),
  };
}

function dispatch(message) {
  assert.equal(listeners.message.length, 1, 'background onMessage listener not registered');
  return listeners.message[0](message);
}

before(async () => {
  background.main();
  await waitFor(
    () => listeners.message.length === 1 && menus.length >= 4 && broadcasts.length >= 1,
    'background startup',
  );
});

// ---------------------------------------------------------------------------
// Static request-contract tests (messages.ts <-> background.ts <-> callers)
// ---------------------------------------------------------------------------

test('contract: every BackgroundRequest method in messages.ts is handled in background.ts', () => {
  const messagesSource = fs.readFileSync(path.join(ROOT, 'lib/messages.ts'), 'utf8');
  const declared = [
    ...new Set([...messagesSource.matchAll(/method:\s*'([^']+)'/g)].map((match) => match[1])),
  ].sort();
  assert.equal(declared.length, 10);
  assert.deepEqual(declared, [
    'cachedStatus',
    'cancel',
    'enqueue',
    'listJobs',
    'openApp',
    'probe',
    'reconnect',
    'reveal',
    'settingsChanged',
    'status',
  ]);

  const backgroundSource = fs.readFileSync(
    path.join(ROOT, 'entrypoints/background.ts'),
    'utf8',
  );
  const start = backgroundSource.indexOf('async function handleRequest');
  assert.notEqual(start, -1, 'handleRequest not found');
  const end = backgroundSource.indexOf('export default defineBackground', start);
  assert.notEqual(end, -1, 'end of handleRequest not found');
  const body = backgroundSource.slice(start, end);
  const handled = [...new Set([...body.matchAll(/case '([^']+)':/g)].map((match) => match[1]))].sort();
  assert.deepEqual(handled, declared);
});

test('contract: entrypoint callers only send declared BackgroundRequest methods', () => {
  const messagesSource = fs.readFileSync(path.join(ROOT, 'lib/messages.ts'), 'utf8');
  const declared = new Set(
    [...messagesSource.matchAll(/method:\s*'([^']+)'/g)].map((match) => match[1]),
  );
  for (const page of ['popup', 'options', 'onboarding']) {
    const source = fs.readFileSync(path.join(ROOT, 'entrypoints', page, 'main.ts'), 'utf8');
    for (const match of source.matchAll(/\bbg(?:<[^>]*>)?\('([^']+)'/g)) {
      assert.ok(declared.has(match[1]), `${page} calls undeclared method ${match[1]}`);
    }
    for (const match of source.matchAll(/method:\s*'([^']+)'/g)) {
      assert.ok(declared.has(match[1]), `${page} sends undeclared method ${match[1]}`);
    }
  }
});

// ---------------------------------------------------------------------------
// Message guard + dispatch routing
// ---------------------------------------------------------------------------

test('onMessage ignores non-object, foreign-scope and event messages', async () => {
  resetState();
  let connects = 0;
  connectNativeImpl = () => {
    connects += 1;
    throw new Error('Specified native messaging host not found.');
  };
  const foreign = [
    undefined,
    null,
    0,
    'status',
    {},
    { scope: 'other', kind: 'request', method: 'status' },
    { scope: 'zylra', kind: 'event', event: { v: 1, type: 'status' } },
    { scope: 'zylra', kind: 'reply', method: 'status' },
  ];
  for (const message of foreign) {
    assert.equal(dispatch(message), undefined, JSON.stringify(message));
  }
  assert.equal(connects, 0);
  assert.deepEqual(notifications, []);
});

test('unknown request methods fail with UNKNOWN without touching the host', async () => {
  resetState();
  const response = await dispatch(request('notAMethod'));
  assert.deepEqual(response, { ok: false, error: 'unknown method', code: 'UNKNOWN' });
  assert.equal(broadcasts.length, 0);
});

test('status request connects, returns the host status and broadcasts it', async () => {
  resetState();
  const port = usePort(connectedPort());
  const response = await dispatch(request('status'));
  assert.equal(response.ok, true);
  assert.equal(response.data.connected, true);
  assert.equal(response.data.hostPresent, true);
  assert.equal(response.data.appRunning, true);
  assert.equal(response.data.hostMissing, false);
  assert.equal(response.data.hostForbidden, false);
  assert.equal(response.data.hostVersion, '1.0.3');
  assert.equal(response.data.appVersion, '0.5.4');
  assert.deepEqual(response.data.protocol, { min: 1, max: 2 });
  assert.equal(response.data.lastError, '');
  assert.equal(response.data.hostFailure, null);
  assert.deepEqual(port.posted.map((msg) => msg.type), ['hello']);

  const event = broadcasts.at(-1);
  assert.equal(event.scope, 'zylra');
  assert.equal(event.kind, 'event');
  assert.equal(event.event.v, 1);
  assert.equal(event.event.type, 'status');
  assert.deepEqual(event.event.payload, response.data);

  const cached = await dispatch(request('cachedStatus'));
  assert.deepEqual(cached, { ok: true, data: response.data });
  assert.equal(sessionStore.status.connected, true);
});

test('routes probe, enqueue, listJobs, cancel, reveal and openApp to the host', async () => {
  resetState();
  const probeResult = {
    url: 'https://example.com/watch',
    engine: 'ytdlp',
    title: 'Example',
    extractor: 'generic',
    thumbnail: '',
    duration: '12',
    formats: [],
  };
  const job = {
    jobId: 7,
    url: 'https://example.com/file.zip',
    title: 'file.zip',
    state: 'downloading',
    percent: 10,
    speed: '1 MB/s',
    eta: '00:10',
    filename: 'file.zip',
    preset: 'best',
    downloadedBytes: 100,
    totalBytes: 1000,
    speedBps: 1000000,
    error: '',
    createdAt: 1,
  };
  const seen = [];
  const enqueueParams = {
    url: 'https://example.com/file.zip',
    pageUrl: 'https://example.com/page',
    preset: '1080p',
    playlist: 'item',
    title: 'file.zip',
  };
  const port = usePort(
    connectedPort({
      probe: (msg, p) => {
        seen.push(['probe', msg.payload]);
        respond(p, msg, probeResult);
      },
      enqueue: (msg, p) => {
        seen.push(['enqueue', msg.payload]);
        respond(p, msg, { jobId: 7, duplicate: true });
      },
      listJobs: (msg, p) => {
        seen.push(['listJobs', msg.payload]);
        respond(p, msg, { jobs: [job] });
      },
      cancel: (msg, p) => {
        seen.push(['cancel', msg.payload]);
        respond(p, msg, null);
      },
      revealFile: (msg, p) => {
        seen.push(['revealFile', msg.payload]);
        respond(p, msg, null);
      },
      openApp: (msg, p) => {
        seen.push(['openApp', msg.payload]);
        respond(p, msg, null);
      },
    }),
  );

  assert.deepEqual(await dispatch(request('probe', { url: 'https://example.com/watch' })), {
    ok: true,
    data: probeResult,
  });
  assert.deepEqual(await dispatch(request('enqueue', enqueueParams)), {
    ok: true,
    data: { jobId: 7, duplicate: true },
  });
  assert.deepEqual(await dispatch(request('listJobs')), { ok: true, data: [job] });
  assert.deepEqual(await dispatch(request('cancel', { jobId: 7 })), { ok: true, data: null });
  assert.deepEqual(await dispatch(request('reveal', { jobId: 3 })), { ok: true, data: null });
  assert.deepEqual(await dispatch(request('openApp')), { ok: true, data: null });

  assert.deepEqual(seen, [
    ['probe', { url: 'https://example.com/watch' }],
    ['enqueue', enqueueParams],
    ['listJobs', undefined],
    ['cancel', { jobId: 7 }],
    ['revealFile', { jobId: 3 }],
    ['openApp', undefined],
  ]);
  assert.equal(port.posted.filter((msg) => msg.type === 'hello').length, 1);
  assert.equal(port.posted.filter((msg) => msg.type === 'reveal').length, 0);
});

test('settingsChanged re-initialises i18n and rebuilds the context menus', async () => {
  resetState();
  const response = await dispatch(request('settingsChanged'));
  assert.deepEqual(response, { ok: true, data: null });
  assert.deepEqual(
    menus.map((menu) => menu.id),
    ['zylra-root', 'zylra-best', 'zylra-1080', 'zylra-audio'],
  );
  assert.equal(menus[0].title, t('download'));
  assert.equal(menus[1].title, t('best'));
  assert.equal(menus[2].title, `${t('quality')} · 1080p`);
  assert.equal(menus[3].title, t('audioOnly'));
  for (const item of menus.slice(1)) assert.equal(item.parentId, 'zylra-root');
});

test('concurrent menu rebuilds never create duplicate ids', async () => {
  resetState();
  // Worker startup, onInstalled, onStartup and settingsChanged all rebuild
  // the menus; overlapping calls used to interleave removeAll/create and
  // throw "Cannot create item with duplicate id zylra-root".
  await Promise.all([
    dispatch(request('settingsChanged')),
    dispatch(request('settingsChanged')),
    dispatch(request('settingsChanged')),
  ]);
  assert.deepEqual(duplicateMenuIds, []);
  assert.deepEqual(
    menus.map((menu) => menu.id),
    ['zylra-root', 'zylra-best', 'zylra-1080', 'zylra-audio'],
  );
});

test('reconnect drops the active port and performs a fresh active handshake', async () => {
  resetState();
  const ports = [];
  connectNativeImpl = () => {
    const port = connectedPort();
    ports.push(port);
    return port;
  };
  await dispatch(request('status'));
  assert.equal(ports.length, 1);

  const response = await dispatch(request('reconnect'));
  assert.equal(response.ok, true);
  assert.equal(ports.length, 2);
  assert.equal(ports[0].disconnected, true);
  assert.equal(ports[1].posted.filter((msg) => msg.type === 'hello').length, 1);
  assert.equal(ports[1].posted[0].v, 1);
  assert.equal(ports[1].posted[0].payload.protocol, 2);
  assert.equal('passive' in ports[1].posted[0].payload, false);
  assert.equal(response.data.connected, true);
});

// ---------------------------------------------------------------------------
// Error classification into BackgroundResponse.code
// ---------------------------------------------------------------------------

test('missing and forbidden hosts map to HOST_MISSING / HOST_FORBIDDEN', async () => {
  resetState();
  connectNativeImpl = () => {
    throw new Error('Specified native messaging host not found.');
  };
  let response = await dispatch(request('probe', { url: 'https://example.com/v' }));
  assert.equal(response.ok, false);
  assert.equal(response.code, 'HOST_MISSING');
  assert.match(response.error, /native messaging host not found/i);

  response = await dispatch(request('status'));
  assert.equal(response.ok, true);
  assert.equal(response.data.connected, false);
  assert.equal(response.data.hostMissing, true);
  assert.equal(response.data.hostForbidden, false);
  assert.equal(response.data.hostFailure, 'missing');
  assert.match(response.data.lastError, /native messaging host not found/i);

  connectNativeImpl = () => {
    throw new Error('Access to the specified native messaging host is forbidden.');
  };
  native.drop();
  response = await dispatch(request('listJobs'));
  assert.equal(response.ok, false);
  assert.equal(response.code, 'HOST_FORBIDDEN');

  response = await dispatch(request('status'));
  assert.equal(response.ok, true);
  assert.equal(response.data.hostMissing, false);
  assert.equal(response.data.hostForbidden, true);
  assert.equal(response.data.hostFailure, 'forbidden');
  assert.equal(response.data.hostPresent, true);
});

test('bridge, app and host-code failures map to the expected response codes', async () => {
  resetState();
  // Host exists but the hello fails with the generic Chrome bridge error.
  const silent = makePort((msg, p) => {
    if (msg.type === 'hello') {
      errorEnvelope(p, msg, 'UNKNOWN', 'Error when communicating with the native messaging host.');
    }
  });
  usePort(silent);
  let response = await dispatch(request('probe', { url: 'https://example.com/v' }));
  assert.equal(response.ok, false);
  assert.equal(response.code, 'BRIDGE_UNKNOWN');
  assert.equal(response.error, 'the bridge did not answer — reinstall the bridge');

  // Host hello failure with APP_TIMEOUT/APP_UNAVAILABLE: the bridge answered,
  // so the response is APP_UNAVAILABLE and status keeps the app failure kind.
  for (const [hostCode, message] of [
    ['APP_TIMEOUT', 'the Zylra app did not answer in time'],
    ['APP_UNAVAILABLE', 'the Zylra app stopped responding'],
  ]) {
    const timedOut = usePort(
      makePort((msg, p) => {
        if (msg.type === 'hello') errorEnvelope(p, msg, hostCode, message);
      }),
    );
    response = await dispatch(request('probe', { url: 'https://example.com/v' }));
    assert.equal(response.ok, false);
    assert.equal(response.code, 'APP_UNAVAILABLE', message);
    const status = await dispatch(request('status'));
    assert.equal(status.ok, true);
    assert.equal(status.data.hostFailure, 'app');
    assert.equal(status.data.lastError, message);
    assert.equal(status.data.hostPresent, true);
    assert.notEqual(timedOut.posted.filter((msg) => msg.type === 'probe').length, 1);
  }

  const cases = [
    ['APP_UNAVAILABLE', 'app unavailable', 'APP_UNAVAILABLE', undefined],
    ['APP_TIMEOUT', 'app timed out', 'APP_UNAVAILABLE', undefined],
    [undefined, 'Specified native messaging host not found.', 'HOST_MISSING', undefined],
    [undefined, 'Access to the specified native messaging host is forbidden.', 'HOST_FORBIDDEN', undefined],
    ['SOMETHING_ELSE', 'boom', 'UNKNOWN', 'boom'],
  ];
  for (const [hostCode, message, expectedCode, expectedError] of cases) {
    const port = usePort(
      connectedPort({
        probe: (msg, p) => errorEnvelope(p, msg, hostCode, message),
      }),
    );
    response = await dispatch(request('probe', { url: 'https://example.com/v' }));
    assert.equal(response.ok, false, `code=${hostCode} message=${message}`);
    assert.equal(response.code, expectedCode, `code=${hostCode} message=${message}`);
    if (expectedError) assert.equal(response.error, expectedError);
    assert.equal(port.posted.filter((msg) => msg.type === 'probe').length, 1);
  }
});

// ---------------------------------------------------------------------------
// Context menu + duplicate enqueue handling
// ---------------------------------------------------------------------------

test('context menu enqueues with the menu preset and settings, and notifies on duplicate', async () => {
  resetState();
  localStore.settings = { defaultPlaylist: 'all', notifyOnComplete: true, language: 'en' };
  const posted = [];
  usePort(
    connectedPort({
      enqueue: (msg, p) => {
        posted.push(msg.payload);
        respond(p, msg, { jobId: 9, duplicate: true });
      },
    }),
  );
  await listeners.menuClick[0]({
    menuItemId: 'zylra-1080',
    linkUrl: 'https://cdn.example.com/file.zip',
    pageUrl: 'https://example.com/page',
  });
  await waitFor(() => notifications.length === 1, 'duplicate notification');
  assert.deepEqual(posted, [
    {
      url: 'https://cdn.example.com/file.zip',
      pageUrl: 'https://example.com/page',
      preset: '1080p',
      playlist: 'all',
    },
  ]);
  assert.equal(notifications[0].title, 'Zylra');
  assert.equal(notifications[0].message, t('duplicate'));
});

test('context menu maps presets, ignores clicks without a URL and stays quiet without duplicate', async () => {
  resetState();
  localStore.settings = { notifyOnComplete: true };
  const posted = [];
  usePort(
    connectedPort({
      enqueue: (msg, p) => {
        posted.push(msg.payload);
        respond(p, msg, { jobId: posted.length });
      },
    }),
  );
  await listeners.menuClick[0]({ menuItemId: 'zylra-audio', pageUrl: 'https://example.com/post' });
  await listeners.menuClick[0]({ menuItemId: 'zylra-best', linkUrl: 'https://example.com/direct' });
  await listeners.menuClick[0]({ menuItemId: 'zylra-1080' });
  await listeners.menuClick[0]({ menuItemId: 'unknown-item', linkUrl: 'https://example.com/x' });
  assert.deepEqual(posted, [
    {
      url: 'https://example.com/post',
      pageUrl: 'https://example.com/post',
      preset: 'audio_mp3',
      playlist: 'item',
    },
    {
      url: 'https://example.com/direct',
      pageUrl: undefined,
      preset: 'best',
      playlist: 'item',
    },
    {
      url: 'https://example.com/x',
      pageUrl: undefined,
      preset: 'best',
      playlist: 'item',
    },
  ]);
  assert.equal(notifications.length, 0);
});

test('context menu resolves the active TikTok reel on feed pages via scripting', async () => {
  resetState();
  localStore.settings = { defaultPlaylist: 'item' };
  const posted = [];
  usePort(
    connectedPort({
      enqueue: (msg, p) => {
        posted.push(msg.payload);
        respond(p, msg, { jobId: 21 });
      },
    }),
  );
  scriptingImpl = async () => [
    {
      result:
        'https://www.tiktok.com/@creator/video/7300000000000000001?is_from_webapp=1&sender_device=pc',
    },
  ];
  await listeners.menuClick[0](
    {
      menuItemId: 'zylra-best',
      pageUrl: 'https://www.tiktok.com/foryou?lang=en',
    },
    { id: 77, url: 'https://www.tiktok.com/foryou?lang=en' },
  );
  await waitFor(() => posted.length === 1, 'TikTok feed enqueue');
  assert.equal(scriptingCalls.length, 1);
  assert.deepEqual(scriptingCalls[0].target, { tabId: 77 });
  assert.equal(typeof scriptingCalls[0].func, 'function');
  assert.deepEqual(posted[0], {
    url: 'https://www.tiktok.com/@creator/video/7300000000000000001',
    pageUrl: 'https://www.tiktok.com/foryou?lang=en',
    preset: 'best',
    playlist: 'item',
  });
});

test('context menu normalizes direct TikTok video links without scripting', async () => {
  resetState();
  localStore.settings = { defaultPlaylist: 'item' };
  const posted = [];
  usePort(
    connectedPort({
      enqueue: (msg, p) => {
        posted.push(msg.payload);
        respond(p, msg, { jobId: 22 });
      },
    }),
  );
  await listeners.menuClick[0]({
    menuItemId: 'zylra-best',
    linkUrl:
      'https://www.tiktok.com/@creator/video/7300000000000000002?is_from_webapp=1&web_id=9',
    pageUrl: 'https://www.tiktok.com/foryou',
  });
  await waitFor(() => posted.length === 1, 'TikTok direct link enqueue');
  assert.equal(scriptingCalls.length, 0);
  assert.equal(posted[0].url, 'https://www.tiktok.com/@creator/video/7300000000000000002');
});

test('context menu reports enqueue failures through a notification', async () => {
  resetState();
  localStore.settings = { notifyOnComplete: true };
  usePort(
    connectedPort({
      enqueue: (msg, p) => errorEnvelope(p, msg, 'APP_UNAVAILABLE', 'app gone'),
    }),
  );
  await listeners.menuClick[0]({
    menuItemId: 'zylra-best',
    linkUrl: 'https://example.com/file.zip',
  });
  await waitFor(() => notifications.length === 1, 'failure notification');
  assert.equal(notifications[0].title, t('failed'));
  assert.equal(notifications[0].message, 'app gone');
});

// ---------------------------------------------------------------------------
// Download capture flow
// ---------------------------------------------------------------------------

test('capture: confirmed capture cancels and erases the browser download', async () => {
  resetState();
  localStore.settings = { captureEnabled: true, capturePaused: false, captureMinSizeMb: 1 };
  cookieList = [{ name: 'sid', value: 'abc', domain: 'example.com' }];
  const captures = [];
  usePort(
    connectedPort({
      capture: (msg, p) => {
        captures.push(msg.payload);
        respond(p, msg, { captured: true, jobId: 42, fileName: 'file.zip', sizeBytes: 5000000 });
      },
    }),
  );
  await listeners.downloadCreated[0]({
    id: 5,
    url: 'https://origin.example.com/file.zip',
    finalUrl: 'https://cdn.example.com/file.zip',
    mime: 'application/zip',
    totalBytes: 5000000,
    fileSize: 5000000,
    filename: 'C:\\Users\\me\\Downloads\\file.zip',
    referrer: 'https://example.com/page',
    byExtensionId: 'other-extension',
  });
  await waitFor(() => canceled.length === 1 && erased.length === 1, 'capture side effects');
  assert.equal(captures.length, 1);
  assert.deepEqual(captures[0], {
    url: 'https://cdn.example.com/file.zip',
    referrer: 'https://example.com/page',
    userAgent: 'TestBrowser/1.0',
    cookie: 'sid=abc',
    filename: 'file.zip',
    minSizeBytes: 1048576,
  });
  assert.deepEqual(canceled, [5]);
  assert.deepEqual(erased, [{ id: 5 }]);
  assert.deepEqual(notifications, []);
});

test('capture: duplicate result keeps the browser download and notifies', async () => {
  resetState();
  localStore.settings = {
    captureEnabled: true,
    capturePaused: false,
    notifyOnComplete: true,
    language: 'en',
  };
  usePort(
    connectedPort({
      capture: (msg, p) => respond(p, msg, { captured: true, duplicate: true }),
    }),
  );
  await listeners.downloadCreated[0]({
    id: 8,
    url: 'https://example.com/file.zip',
    mime: 'application/zip',
    totalBytes: 5000000,
    filename: 'file.zip',
    byExtensionId: 'other-extension',
  });
  await waitFor(() => notifications.length === 1, 'duplicate notification');
  assert.deepEqual(canceled, []);
  assert.deepEqual(erased, []);
  assert.equal(notifications[0].title, t('appName'));
  assert.equal(notifications[0].message, t('duplicate'));
});

test('capture: auth-required result notifies and leaves the browser download alone', async () => {
  resetState();
  localStore.settings = { captureEnabled: true, notifyOnComplete: true, language: 'en' };
  usePort(
    connectedPort({
      capture: (msg, p) => respond(p, msg, { captured: false, reason: 'auth' }),
    }),
  );
  await listeners.downloadCreated[0]({
    id: 6,
    url: 'https://example.com/file.zip',
    mime: 'application/zip',
    totalBytes: 5000000,
    filename: 'file.zip',
    byExtensionId: 'other-extension',
  });
  await waitFor(() => notifications.length === 1, 'auth notification');
  assert.equal(notifications[0].id, 'zylra-capture-auth');
  assert.equal(notifications[0].title, t('captureAuthTitle'));
  assert.equal(notifications[0].message, t('captureAuthBody'));
  assert.deepEqual(canceled, []);
  assert.deepEqual(erased, []);
});

test('capture: disabled, paused, too-small and own-extension downloads are skipped', async () => {
  resetState();
  let captures = 0;
  usePort(
    connectedPort({
      capture: (msg, p) => {
        captures += 1;
        respond(p, msg, { captured: false, reason: 'invalid' });
      },
      enqueue: () => {},
    }),
  );
  const item = {
    id: 7,
    url: 'https://example.com/file.zip',
    mime: 'application/zip',
    totalBytes: 5000000,
    filename: 'file.zip',
    byExtensionId: 'other-extension',
  };
  localStore.settings = { captureEnabled: false };
  await listeners.downloadCreated[0](item);
  localStore.settings = { captureEnabled: true, capturePaused: true };
  await listeners.downloadCreated[0](item);
  localStore.settings = { captureEnabled: true, capturePaused: false, captureMinSizeMb: 1 };
  await listeners.downloadCreated[0]({ ...item, totalBytes: 100 });
  await listeners.downloadCreated[0]({ ...item, byExtensionId: 'test-extension' });
  await settle(25);
  assert.equal(captures, 0);
  assert.deepEqual(canceled, []);
  assert.deepEqual(erased, []);
  assert.deepEqual(notifications, []);
});

// ---------------------------------------------------------------------------
// Keyboard command + host events
// ---------------------------------------------------------------------------

test('analyze-page command enqueues the active downloadable tab and ignores others', async () => {
  resetState();
  localStore.settings = { defaultPreset: '720p', defaultPlaylist: 'all' };
  currentTabs = [{ url: 'https://example.com/video', title: '  My Video  ' }];
  const enqueued = [];
  usePort(
    connectedPort({
      enqueue: (msg, p) => {
        enqueued.push(msg.payload);
        respond(p, msg, { jobId: 1 });
      },
    }),
  );
  listeners.command[0]('analyze-page');
  await waitFor(() => enqueued.length === 1, 'enqueue from command');
  assert.deepEqual(enqueued[0], {
    url: 'https://example.com/video',
    pageUrl: 'https://example.com/video',
    preset: '720p',
    playlist: 'all',
    title: 'My Video',
  });

  currentTabs = [{ url: 'chrome://settings', title: 'Settings' }];
  listeners.command[0]('analyze-page');
  listeners.command[0]('other-command');
  await settle(25);
  assert.equal(enqueued.length, 1);
});

test('analyze-page command resolves the active TikTok reel on profile pages', async () => {
  resetState();
  localStore.settings = { defaultPreset: 'best', defaultPlaylist: 'item' };
  currentTabs = [
    {
      id: 88,
      url: 'https://www.tiktok.com/@creator?lang=en',
      title: ' creator ',
    },
  ];
  const enqueued = [];
  usePort(
    connectedPort({
      enqueue: (msg, p) => {
        enqueued.push(msg.payload);
        respond(p, msg, { jobId: 3 });
      },
    }),
  );
  scriptingImpl = async () => [
    {
      result:
        'https://www.tiktok.com/@creator/video/7300000000000000003?lang=en',
    },
  ];
  listeners.command[0]('analyze-page');
  await waitFor(() => enqueued.length === 1, 'enqueue from TikTok command');
  assert.equal(scriptingCalls.length, 1);
  assert.deepEqual(scriptingCalls[0].target, { tabId: 88 });
  assert.deepEqual(enqueued[0], {
    url: 'https://www.tiktok.com/@creator/video/7300000000000000003',
    pageUrl: 'https://www.tiktok.com/@creator?lang=en',
    preset: 'best',
    playlist: 'item',
    title: 'creator',
  });
});

test('host job events notify, record recent items deduped/capped and broadcast', async () => {
  resetState();
  localStore.settings = { notifyOnComplete: true, language: 'en' };
  const port = usePort(connectedPort());
  await dispatch(request('status'));

  for (let id = 1; id <= 10; id += 1) {
    port.emit({
      v: 1,
      type: 'jobDone',
      payload: { jobId: id, path: `/tmp/${id}`, title: `File ${id}` },
    });
    await waitFor(
      () => localStore.recent?.[0]?.jobId === id && notifications.length === id,
      `jobDone ${id}`,
    );
  }
  port.emit({
    v: 1,
    type: 'jobDone',
    payload: { jobId: 5, path: '/tmp/5', title: 'File 5' },
  });
  await waitFor(
    () => localStore.recent?.[0]?.jobId === 5 && notifications.length === 11,
    'duplicate jobDone',
  );
  assert.deepEqual(
    localStore.recent.map((entry) => entry.jobId),
    [5, 10, 9, 8, 7, 6, 4, 3],
  );
  for (const notification of notifications) {
    assert.equal(notification.title, t('completed'));
    assert.match(notification.message, /^File \d+$/);
  }

  port.emit({
    v: 1,
    type: 'jobError',
    payload: { jobId: 11, message: 'disk full', code: 'ENOSPC', title: 'Bad' },
  });
  await waitFor(() => notifications.length === 12, 'jobError notification');
  assert.equal(notifications[11].title, t('failed'));
  assert.equal(notifications[11].message, 'disk full');
  assert.ok(
    broadcasts.some((message) => message.kind === 'event' && message.event.type === 'jobDone'),
    'host events are broadcast to the popup',
  );
});
