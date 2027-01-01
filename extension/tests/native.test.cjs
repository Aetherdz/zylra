// Unit tests for extension/lib/native.ts (D6, D7, D2 reconnect, Imp 5, D11).
// Compiled to CommonJS by tests/run.sh; the browser mock is installed before
// the module (and wxt/browser) is loaded.
const test = require('node:test');
const assert = require('node:assert/strict');

const runtime = {
  id: 'test-extension',
  lastError: undefined,
  getManifest: () => ({ version: '1.0.3' }),
  connectCalls: 0,
  connectNative: () => {
    throw new Error('connectNative not stubbed');
  },
};
globalThis.browser = { runtime };
globalThis.navigator = globalThis.navigator || { userAgent: 'test' };

const nativeLib = require('./.out/lib/native.js');
const {
  NativeClient,
  HostMissingError,
  HostForbiddenError,
  AppUnavailableError,
  BRIDGE_HINTS,
  classifyHostError,
  BRIDGE_DID_NOT_ANSWER,
  capture,
  native,
} = nativeLib;

function makePort({ onPost } = {}) {
  const messageListeners = [];
  const disconnectListeners = [];
  const port = {
    posted: [],
    disconnected: false,
    onMessage: { addListener: (fn) => messageListeners.push(fn) },
    onDisconnect: { addListener: (fn) => disconnectListeners.push(fn) },
    postMessage(msg) {
      port.posted.push(msg);
      if (onPost) onPost(msg, port);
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

function helloAck(overrides = {}) {
  return {
    appVersion: '0.5.4',
    protocol: { min: 1, max: 1 },
    appRunning: true,
    hostVersion: '1.0.3',
    appStarting: false,
    ...overrides,
  };
}

function respond(port, msg, payload, type = msg.type) {
  port.emit({ v: 1, type, id: msg.id, payload });
}

test('D6: BRIDGE_HINTS contains the generic Chrome message', () => {
  assert.ok(
    BRIDGE_HINTS.some((hint) => hint.pattern === 'error when communicating with the native messaging host'),
  );
});

test('D6: classifyHostError is table-driven', () => {
  const cases = [
    ['Specified native messaging host not found.', 'missing'],
    ['com.zylra.bridge is not registered', 'missing'],
    ['No such native application com.zylra.bridge', 'missing'],
    ['Access to the specified native messaging host is forbidden.', 'forbidden'],
    ['Failed to start native messaging host.', 'unknown'],
    ['Error when communicating with the native messaging host.', 'unknown'],
    ['Native host has exited.', 'unknown'],
  ];
  for (const [message, expected] of cases) {
    assert.equal(classifyHostError(message), expected, message);
  }
});

test('D6: missing host throws HostMissingError', async () => {
  runtime.connectCalls = 0;
  runtime.connectNative = () => {
    runtime.connectCalls += 1;
    throw new Error('Specified native messaging host not found.');
  };
  const client = new NativeClient();
  await assert.rejects(() => client.ready(), HostMissingError);
  assert.equal(client.hostFailure, 'missing');
  assert.equal(client.hostPresent, false);
});

test('D6: forbidden host gets its own state', async () => {
  runtime.connectNative = () => {
    throw new Error('Access to the specified native messaging host is forbidden.');
  };
  const client = new NativeClient();
  await assert.rejects(() => client.ready(), HostForbiddenError);
  assert.equal(client.hostFailure, 'forbidden');
  assert.equal(client.hostPresent, true);
});

test('D6: bridge present but not answering keeps the live port and own wording', async () => {
  let connects = 0;
  let answer = false;
  const port = makePort({
    onPost(msg) {
      if (msg.type !== 'hello') return;
      if (answer) respond(port, msg, helloAck());
      else {
        port.emit({
          v: 1,
          type: 'error',
          id: msg.id,
          payload: { code: 'UNKNOWN', message: 'Error when communicating with the native messaging host.' },
        });
      }
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await assert.rejects(() => client.ready(), (error) => {
    assert.ok(error instanceof AppUnavailableError);
    assert.equal(error.message, BRIDGE_DID_NOT_ANSWER);
    return true;
  });
  assert.equal(client.hostFailure, 'unknown');
  assert.equal(client.hostPresent, true);
  // The port was kept: the next ready() re-sends hello on the same port.
  answer = true;
  await client.ready();
  assert.equal(connects, 1);
  assert.equal(port.posted.filter((m) => m.type === 'hello').length, 2);
  assert.equal(client.appRunning, true);
});

test('D6: host APP_TIMEOUT/APP_UNAVAILABLE is an app failure, not a dead bridge', async () => {
  for (const [code, message] of [
    ['APP_TIMEOUT', 'the Zylra app did not answer in time'],
    ['APP_UNAVAILABLE', 'the Zylra app stopped responding'],
  ]) {
    let answer = false;
    let connects = 0;
    const port = makePort({
      onPost(msg) {
        if (msg.type !== 'hello') return;
        if (answer) respond(port, msg, helloAck());
        else {
          port.emit({ v: 1, type: 'error', id: msg.id, payload: { code, message } });
        }
      },
    });
    runtime.connectNative = () => {
      connects += 1;
      return port;
    };
    const client = new NativeClient();
    await assert.rejects(() => client.ready(), (error) => {
      assert.ok(error instanceof AppUnavailableError);
      assert.equal(error.message, message);
      assert.equal(error.code, code);
      return true;
    });
    assert.equal(client.hostFailure, 'app');
    assert.equal(client.hostPresent, true);
    assert.equal(client.lastError, message);
    // The port is kept: the next ready() re-sends hello on the same port.
    answer = true;
    await client.ready();
    assert.equal(connects, 1);
    assert.equal(client.appRunning, true);
  }
});

test('D7: appClosed and disconnected envelopes clear hello before emitting and re-handshake next request', async () => {
  const port = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') respond(p, msg, helloAck());
      else if (msg.type === 'listJobs') respond(p, msg, { jobs: [] });
    },
  });
  let connects = 0;
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  const events = [];
  client.onEvent((event) => events.push(event));
  await client.ready();
  assert.equal(client.appRunning, true);

  port.emit({ v: 1, type: 'appClosed', payload: { message: 'the app closed' } });
  assert.equal(client.helloInfo, null);
  assert.equal(client.appRunning, false);
  assert.equal(events.at(-1).type, 'appClosed');

  await client.request('listJobs');
  const types = port.posted.map((m) => m.type);
  assert.ok(types.filter((type) => type === 'hello').length === 2);
  assert.equal(connects, 1);

  port.emit({ v: 1, type: 'disconnected', payload: { message: 'gone' } });
  assert.equal(client.helloInfo, null);
  assert.equal(client.appRunning, false);
});

test('D2: ready() re-sends hello on the live port while the app is starting', async () => {
  let hellos = 0;
  const port = makePort({
    onPost(msg, p) {
      if (msg.type !== 'hello') return;
      hellos += 1;
      if (hellos === 1) respond(p, msg, helloAck({ appRunning: false, appStarting: true, appVersion: '' }));
      else respond(p, msg, helloAck({ appRunning: true }));
    },
  });
  let connects = 0;
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await client.ready();
  assert.equal(client.appRunning, false);
  assert.equal(client.appStarting, true);
  assert.equal(client.helloInfo.hostVersion, '1.0.3');
  await client.ready();
  assert.equal(client.appRunning, true);
  assert.equal(client.appStarting, false);
  assert.equal(connects, 1);
  assert.equal(port.posted.filter((m) => m.type === 'hello').length, 2);
});

test('Imp 5: drop() racing open() cannot clobber the new port or hello', async () => {
  const first = makePort(); // manual: hello never answered until we emit late
  const second = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') respond(p, msg, helloAck({ appVersion: 'new' }));
      else if (msg.type === 'listJobs') respond(p, msg, { jobs: [] });
    },
  });
  const ports = [first, second];
  let connects = 0;
  runtime.connectNative = () => {
    connects += 1;
    return ports[connects - 1];
  };
  const client = new NativeClient();
  const firstReady = client.ready();
  assert.equal(connects, 1);
  assert.equal(first.posted[0].type, 'hello');
  const lateHelloId = first.posted[0].id;

  client.drop();
  const switched = firstReady.then(
    () => 'resolved',
    () => 'rejected',
  );
  await client.ready();
  assert.equal(connects, 2);
  assert.equal(client.helloInfo.appVersion, 'new');
  assert.equal(await switched, 'rejected');
  assert.equal(first.disconnected, true);

  // Late reply on the old port must be ignored.
  first.emit({
    v: 1,
    type: 'hello',
    id: lateHelloId,
    payload: helloAck({ appVersion: 'old' }),
  });
  assert.equal(client.helloInfo.appVersion, 'new');
  first.emit({ v: 1, type: 'appClosed', payload: {} });
  assert.equal(client.appRunning, true);
  // A new request still posts on the second port.
  await client.request('listJobs');
  assert.equal(second.posted.at(-1).type, 'listJobs');
});

test('D11: disconnect reconnects lazily on the next request, not eagerly', async () => {
  let connects = 0;
  const makeConnected = () =>
    makePort({
      onPost(msg, p) {
        if (msg.type === 'hello') respond(p, msg, helloAck());
        else if (msg.type === 'listJobs') respond(p, msg, { jobs: [] });
      },
    });
  const ports = [makeConnected(), makeConnected()];
  runtime.connectNative = () => {
    const port = ports[connects];
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  const events = [];
  client.onEvent((event) => events.push(event));
  await client.ready();
  assert.equal(connects, 1);

  runtime.lastError = { message: 'Native host has exited.' };
  ports[0].fireDisconnect();
  runtime.lastError = undefined;
  assert.equal(connects, 1, 'must not reconnect eagerly');
  assert.equal(events.at(-1).type, 'disconnected');
  assert.equal(client.hostFailure, 'unknown');
  assert.equal(client.hostPresent, true);

  const result = await client.request('listJobs');
  assert.deepEqual(result, { jobs: [] });
  assert.equal(connects, 2);
  assert.equal(client.appRunning, true);
});

test('passive: readyPassive sends hello with passive:true and reports appRunning:false', async () => {
  let connects = 0;
  const port = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') {
        respond(p, msg, helloAck({ appRunning: false, appStarting: false, appVersion: '' }));
      }
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await client.readyPassive();
  assert.equal(connects, 1);
  const hellos = port.posted.filter((msg) => msg.type === 'hello');
  assert.equal(hellos.length, 1);
  assert.equal(hellos[0].payload.passive, true);
  assert.equal(hellos[0].payload.protocol, 2);
  assert.equal(client.appRunning, false);
  assert.equal(client.appStarting, false);
  assert.equal(client.connected, true);
  assert.equal(client.hostFailure, null);
});

test('passive: existing port re-handshakes passive and is a no-op once the app is running', async () => {
  let connects = 0;
  let running = false;
  const port = makePort({
    onPost(msg, p) {
      if (msg.type !== 'hello') return;
      respond(
        p,
        msg,
        helloAck({ appRunning: running, appStarting: false, appVersion: running ? '0.5.4' : '' }),
      );
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await client.readyPassive();
  await client.readyPassive();
  assert.equal(connects, 1);
  const hellos = port.posted.filter((msg) => msg.type === 'hello');
  assert.equal(hellos.length, 2);
  assert.ok(hellos.every((msg) => msg.payload.passive === true));
  assert.equal(client.appRunning, false);

  running = true;
  await client.readyPassive();
  const after = port.posted.filter((msg) => msg.type === 'hello');
  assert.equal(after.length, 3);
  assert.equal(after[2].payload.passive, true);
  assert.equal(client.appRunning, true);

  await client.readyPassive();
  assert.equal(port.posted.filter((msg) => msg.type === 'hello').length, 3);
  assert.equal(connects, 1);
});

test('race: active ready() after a passive connection sends an active hello and handles appStarting', async () => {
  let connects = 0;
  const hellos = [];
  const port = makePort({
    onPost(msg, p) {
      if (msg.type !== 'hello') return;
      hellos.push(msg);
      if (hellos.length === 1) {
        respond(p, msg, helloAck({ appRunning: false, appStarting: false, appVersion: '' }));
      } else {
        respond(p, msg, helloAck({ appRunning: false, appStarting: true, appVersion: '' }));
      }
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await client.readyPassive();
  assert.equal(client.appRunning, false);
  assert.equal(client.appStarting, false);

  await client.ready();
  assert.equal(connects, 1);
  assert.equal(hellos.length, 2);
  assert.equal(hellos[0].payload.passive, true);
  assert.equal('passive' in hellos[1].payload, false);
  assert.equal(client.appRunning, false);
  assert.equal(client.appStarting, true);
});

test('race: active ready() while passive hello is in flight ends with an active hello', async () => {
  let connects = 0;
  const hellos = [];
  const port = makePort({
    onPost(msg, p) {
      if (msg.type !== 'hello') return;
      hellos.push(msg);
      if (hellos.length === 1) return; // passive reply is deferred
      respond(p, msg, helloAck({ appRunning: false, appStarting: true, appVersion: '' }));
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  const passive = client.readyPassive();
  const active = client.ready();
  assert.equal(connects, 1);
  assert.equal(hellos.length, 1);
  assert.equal(hellos[0].payload.passive, true);

  respond(
    port,
    hellos[0],
    helloAck({ appRunning: false, appStarting: false, appVersion: '' }),
  );
  await passive;
  await active;
  assert.equal(connects, 1);
  assert.equal(hellos.length, 2);
  assert.equal(hellos[0].payload.passive, true);
  assert.equal('passive' in hellos[1].payload, false);
  assert.equal(client.appRunning, false);
  assert.equal(client.appStarting, true);
});

test('D6: passive readyPassive classifies missing and forbidden hosts', async () => {
  runtime.connectNative = () => {
    throw new Error('Specified native messaging host not found.');
  };
  const missing = new NativeClient();
  await assert.rejects(() => missing.readyPassive(), HostMissingError);
  assert.equal(missing.hostFailure, 'missing');
  assert.equal(missing.hostPresent, false);

  runtime.connectNative = () => {
    throw new Error('Access to the specified native messaging host is forbidden.');
  };
  const forbidden = new NativeClient();
  await assert.rejects(() => forbidden.readyPassive(), HostForbiddenError);
  assert.equal(forbidden.hostFailure, 'forbidden');
  assert.equal(forbidden.hostPresent, true);
});

test('D6: passive unknown failure keeps the live port for the next passive hello', async () => {
  let connects = 0;
  let answer = false;
  const hellos = [];
  const port = makePort({
    onPost(msg, p) {
      if (msg.type !== 'hello') return;
      hellos.push(msg);
      if (answer) respond(p, msg, helloAck());
      else {
        p.emit({
          v: 1,
          type: 'error',
          id: msg.id,
          payload: {
            code: 'UNKNOWN',
            message: 'Error when communicating with the native messaging host.',
          },
        });
      }
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await assert.rejects(() => client.readyPassive(), (error) => {
    assert.ok(error instanceof AppUnavailableError);
    assert.equal(error.message, BRIDGE_DID_NOT_ANSWER);
    return true;
  });
  assert.equal(client.hostFailure, 'unknown');
  assert.equal(client.hostPresent, true);

  answer = true;
  await client.readyPassive();
  assert.equal(connects, 1);
  assert.equal(hellos.length, 2);
  assert.ok(hellos.every((msg) => msg.payload.passive === true));
  assert.equal(client.appRunning, true);
});

test('Imp 5: drop() during a passive->active chain rejects the active caller', async () => {
  const first = makePort(); // passive hello never answered
  const second = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') respond(p, msg, helloAck({ appVersion: 'new' }));
    },
  });
  const ports = [first, second];
  let connects = 0;
  runtime.connectNative = () => {
    connects += 1;
    return ports[connects - 1];
  };
  const client = new NativeClient();
  const passive = client.readyPassive();
  assert.equal(connects, 1);
  const active = client.ready();
  client.drop();
  const passiveResult = passive.then(
    () => 'resolved',
    () => 'rejected',
  );
  const activeResult = active.then(
    () => 'resolved',
    () => 'rejected',
  );
  await client.ready();
  assert.equal(connects, 2);
  assert.equal(client.helloInfo.appVersion, 'new');
  assert.equal(await passiveResult, 'rejected');
  assert.equal(await activeResult, 'rejected');
  assert.equal(first.disconnected, true);
});

test('protocol: ack {min:1,max:2} negotiates 2 and keeps envelope v 1', async () => {
  let connects = 0;
  const port = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') respond(p, msg, helloAck({ protocol: { min: 1, max: 2 } }));
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  assert.equal(client.protocolVersion, 1);
  await client.ready();
  const hellos = port.posted.filter((msg) => msg.type === 'hello');
  assert.equal(connects, 1);
  assert.equal(hellos.length, 1);
  assert.equal(hellos[0].v, 1);
  assert.equal(hellos[0].payload.protocol, 2);
  assert.equal(client.protocolVersion, 2);
  assert.equal(client.appRunning, true);
});

test('protocol: ack {min:1,max:1} negotiates 1 without retrying hello', async () => {
  let connects = 0;
  const port = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') respond(p, msg, helloAck({ protocol: { min: 1, max: 1 } }));
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await client.ready();
  assert.equal(connects, 1);
  assert.equal(port.posted.filter((msg) => msg.type === 'hello').length, 1);
  assert.equal(client.protocolVersion, 1);
});

test('protocol: invalid or too-new ack falls back to 1', async () => {
  const cases = [
    undefined,
    null,
    {},
    { min: 1 },
    { min: '1', max: 2 },
    { min: 3, max: 3 },
    { min: 2, max: 1 },
  ];
  for (const protocol of cases) {
    const ack = helloAck();
    delete ack.protocol;
    if (protocol !== undefined) ack.protocol = protocol;
    const port = makePort({
      onPost(msg, p) {
        if (msg.type === 'hello') respond(p, msg, ack);
      },
    });
    runtime.connectNative = () => port;
    const client = new NativeClient();
    await client.ready();
    assert.equal(client.protocolVersion, 1, JSON.stringify(protocol));
  }
});

test('protocol: PROTOCOL_UNSUPPORTED falls back to protocol 1 on the same port (active)', async () => {
  let connects = 0;
  const hellos = [];
  const port = makePort({
    onPost(msg, p) {
      if (msg.type !== 'hello') return;
      hellos.push(msg);
      if (msg.payload.protocol === 2) {
        p.emit({
          v: 1,
          type: 'error',
          id: msg.id,
          payload: { code: 'PROTOCOL_UNSUPPORTED', message: 'protocol 2 is not supported' },
        });
      } else {
        respond(p, msg, helloAck({ protocol: { min: 1, max: 1 } }));
      }
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await client.ready();
  assert.equal(connects, 1);
  assert.equal(hellos.length, 2);
  assert.equal(hellos[0].v, 1);
  assert.equal(hellos[0].payload.protocol, 2);
  assert.equal(hellos[1].payload.protocol, 1);
  assert.equal('passive' in hellos[1].payload, false);
  assert.equal(client.protocolVersion, 1);
  assert.equal(client.appRunning, true);
});

test('protocol: PROTOCOL_UNSUPPORTED fallback also works for passive and rehandshake', async () => {
  let connects = 0;
  const hellos = [];
  const port = makePort({
    onPost(msg, p) {
      if (msg.type !== 'hello') return;
      hellos.push(msg);
      if (msg.payload.protocol === 2) {
        p.emit({
          v: 1,
          type: 'error',
          id: msg.id,
          payload: { code: 'PROTOCOL_UNSUPPORTED', message: 'protocol 2 is not supported' },
        });
      } else {
        respond(p, msg, helloAck({ protocol: { min: 1, max: 1 } }));
      }
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await client.readyPassive();
  assert.equal(connects, 1);
  assert.equal(hellos.length, 2);
  assert.ok(hellos.every((msg) => msg.payload.passive === true));
  assert.equal(hellos[1].payload.protocol, 1);
  assert.equal(client.protocolVersion, 1);

  // appClosed clears hello/protocol; the next passive handshake falls back again.
  port.emit({ v: 1, type: 'appClosed', payload: {} });
  assert.equal(client.protocolVersion, 1);
  await client.readyPassive();
  assert.equal(connects, 1);
  assert.equal(hellos.length, 4);
  assert.equal(hellos[2].payload.protocol, 2);
  assert.equal(hellos[3].payload.protocol, 1);
  assert.equal(client.protocolVersion, 1);
});

test('protocol: retry failure with PROTOCOL_UNSUPPORTED propagates once', async () => {
  let connects = 0;
  const hellos = [];
  const port = makePort({
    onPost(msg, p) {
      if (msg.type !== 'hello') return;
      hellos.push(msg);
      p.emit({
        v: 1,
        type: 'error',
        id: msg.id,
        payload: { code: 'PROTOCOL_UNSUPPORTED', message: 'unsupported' },
      });
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await assert.rejects(() => client.ready(), (error) => {
    assert.equal(error.code, 'PROTOCOL_UNSUPPORTED');
    return true;
  });
  assert.equal(connects, 1);
  assert.equal(hellos.length, 2);
  assert.equal(client.protocolVersion, 1);
});

test('protocol: drop and disconnect reset protocolVersion to 1', async () => {
  let connects = 0;
  const port = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') respond(p, msg, helloAck({ protocol: { min: 1, max: 2 } }));
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await client.ready();
  assert.equal(client.protocolVersion, 2);
  client.drop();
  assert.equal(client.protocolVersion, 1);
  await client.ready();
  assert.equal(client.protocolVersion, 2);
  runtime.lastError = { message: 'Native host has exited.' };
  port.fireDisconnect();
  runtime.lastError = undefined;
  assert.equal(client.protocolVersion, 1);
});

test('requestPassive: rejects when app is not running, otherwise sends without active hello', async () => {
  let running = false;
  let connects = 0;
  const port = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') {
        respond(
          p,
          msg,
          helloAck({
            protocol: { min: 1, max: 2 },
            appRunning: running,
            appVersion: running ? '0.5.4' : '',
          }),
        );
      } else if (msg.type === 'listJobs') {
        respond(p, msg, { jobs: [] });
      }
    },
  });
  runtime.connectNative = () => {
    connects += 1;
    return port;
  };
  const client = new NativeClient();
  await assert.rejects(() => client.requestPassive('listJobs'), (error) => {
    assert.ok(error instanceof AppUnavailableError);
    assert.equal(error.message, 'the desktop app is not running');
    return true;
  });
  assert.equal(client.protocolVersion, 2);

  running = true;
  const result = await client.requestPassive('listJobs');
  assert.deepEqual(result, { jobs: [] });
  assert.equal(connects, 1);
  const hellos = port.posted.filter((msg) => msg.type === 'hello');
  assert.equal(hellos.length, 2);
  assert.equal(hellos[1].payload.passive, true);
  const jobs = port.posted.filter((msg) => msg.type === 'listJobs');
  assert.equal(jobs.length, 1);
  assert.equal(jobs[0].v, 1);
});

test('capture: rejects when the app is not running', async () => {
  native.drop();
  const port = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') {
        respond(p, msg, helloAck({ appRunning: false, appStarting: false, appVersion: '' }));
      }
    },
  });
  runtime.connectNative = () => port;
  await assert.rejects(() => capture({ url: 'https://example.com/file.zip' }), (error) => {
    assert.ok(error instanceof AppUnavailableError);
    assert.equal(error.message, 'the desktop app is not running');
    return true;
  });
  assert.equal(port.posted.filter((msg) => msg.type === 'capture').length, 0);
  native.drop();
});

test('capture: rejects with a newer-app message when negotiated protocol < 2', async () => {
  native.drop();
  const port = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') respond(p, msg, helloAck({ protocol: { min: 1, max: 1 } }));
    },
  });
  runtime.connectNative = () => port;
  await assert.rejects(() => capture({ url: 'https://example.com/file.zip' }), (error) => {
    assert.ok(error instanceof AppUnavailableError);
    assert.equal(error.message, 'browser capture needs a newer Zylra app');
    return true;
  });
  assert.equal(native.protocolVersion, 1);
  assert.equal(port.posted.filter((msg) => msg.type === 'capture').length, 0);
  native.drop();
});

test('capture: sends the request on protocol 2 and returns the result', async () => {
  native.drop();
  const resultPayload = { captured: true, jobId: 42, fileName: 'file.zip', sizeBytes: 5000000 };
  const port = makePort({
    onPost(msg, p) {
      if (msg.type === 'hello') respond(p, msg, helloAck({ protocol: { min: 1, max: 2 } }));
      else if (msg.type === 'capture') respond(p, msg, resultPayload);
    },
  });
  runtime.connectNative = () => port;
  const request = {
    url: 'https://example.com/file.zip',
    referrer: 'https://example.com/',
    cookie: 'sid=abc',
    minSizeBytes: 1048576,
  };
  const result = await capture(request);
  assert.deepEqual(result, resultPayload);
  const captures = port.posted.filter((msg) => msg.type === 'capture');
  assert.equal(captures.length, 1);
  assert.equal(captures[0].v, 1);
  assert.deepEqual(captures[0].payload, request);
  assert.equal(native.protocolVersion, 2);
  native.drop();
});
