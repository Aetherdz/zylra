import { browser } from 'wxt/browser';
import type { Browser } from 'wxt/browser';
import {
  HOST_NAME,
  PROTOCOL_MIN,
  PROTOCOL_VERSION,
  type CaptureRequest,
  type CaptureResult,
  type Envelope,
  type HelloAck,
  type Job,
  type JobDoneEvent,
  type JobErrorEvent,
  type ListJobsResult,
  type EnqueueRequest,
  type ProbeResult,
} from './protocol';

export type HostFailure = 'missing' | 'forbidden' | 'unknown' | 'app';

/** Hello fallback: the host answers within 3 s, so 15 s is only a safety net. */
const HELLO_TIMEOUT_MS = 15000;
/** Probe timeout (host deadline is 20 s). */
const PROBE_TIMEOUT_MS = 25000;

export const BRIDGE_DID_NOT_ANSWER = 'the bridge did not answer — reinstall the bridge';

export class HostMissingError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'HostMissingError';
  }
}

export class HostForbiddenError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'HostForbiddenError';
  }
}

/** The bridge exists (Chrome launched it) but did not answer validly (D6). */
export class AppUnavailableError extends Error {
  constructor(message: string = BRIDGE_DID_NOT_ANSWER) {
    super(message);
    this.name = 'AppUnavailableError';
  }
}

export class ProtocolTimeoutError extends Error {
  constructor(type: string) {
    super(`timed out waiting for ${type}`);
    this.name = 'ProtocolTimeoutError';
  }
}

/**
 * Chrome's documented native-messaging error strings, mapped to the states the
 * UI must tell apart (D6). `missing` means install the bridge; `forbidden`
 * means the extension id is not in allowed_origins; `unknown` means the bridge
 * is present but did not answer; `app` means the host answered with a
 * structured `APP_TIMEOUT`/`APP_UNAVAILABLE` error, so the bridge is healthy
 * and the desktop app is the problem.
 */
export const BRIDGE_HINTS: ReadonlyArray<{ pattern: string; kind: HostFailure }> = [
  { pattern: 'access to the specified native messaging host is forbidden', kind: 'forbidden' },
  { pattern: 'access forbidden', kind: 'forbidden' },
  { pattern: 'specified native messaging host not found', kind: 'missing' },
  { pattern: 'native messaging host not found', kind: 'missing' },
  { pattern: 'not found', kind: 'missing' },
  { pattern: 'not registered', kind: 'missing' },
  { pattern: 'not installed', kind: 'missing' },
  { pattern: 'no such native application', kind: 'missing' },
  { pattern: 'does not exist', kind: 'missing' },
  { pattern: 'failed to start native messaging host', kind: 'unknown' },
  { pattern: 'failed to start', kind: 'unknown' },
  { pattern: 'error when communicating with the native messaging host', kind: 'unknown' },
  { pattern: 'error when communicating', kind: 'unknown' },
  { pattern: 'native host has exited', kind: 'unknown' },
];

export function classifyHostError(message: string): HostFailure {
  const text = (message || '').toLowerCase();
  for (const hint of BRIDGE_HINTS) {
    if (text.includes(hint.pattern)) return hint.kind;
  }
  return 'unknown';
}

type Pending = {
  resolve: (value: unknown) => void;
  reject: (error: Error) => void;
  timer: ReturnType<typeof setTimeout>;
};

type EventListener = (event: Envelope) => void;

function randomId(): string {
  const bytes = new Uint8Array(16);
  crypto.getRandomValues(bytes);
  return [...bytes].map((byte) => byte.toString(16).padStart(2, '0')).join('');
}

type ConnectMode = 'active' | 'passive';

function negotiateProtocol(ack: HelloAck | undefined | null, offered: number): number {
  const range = ack?.protocol;
  if (!range || typeof range !== 'object') return 1;
  const { min, max } = range;
  if (
    typeof min !== 'number' ||
    !Number.isFinite(min) ||
    typeof max !== 'number' ||
    !Number.isFinite(max)
  ) {
    return 1;
  }
  if (min > offered || min > max) return 1;
  return Math.min(offered, Math.max(PROTOCOL_MIN, max));
}

export class NativeClient {
  private port: Browser.runtime.Port | null = null;
  private connecting: Promise<void> | null = null;
  private connectingMode: ConnectMode | null = null;
  private pending = new Map<string, Pending>();
  private listeners = new Set<EventListener>();
  private lastErrorText = '';
  private hello: HelloAck | null = null;
  private protocol = 1;
  private failureKind: HostFailure | null = null;
  private hostSeen = false;
  /** Bumped by drop() so a late open() can never clobber newer state (Imp 5). */
  private generation = 0;

  get lastError(): string {
    return this.lastErrorText;
  }

  get helloInfo(): HelloAck | null {
    return this.hello;
  }

  /** Negotiated protocol version: 1 before hello and when the peer is v1-only. */
  get protocolVersion(): number {
    return this.protocol;
  }

  get appRunning(): boolean {
    return this.hello?.appRunning === true;
  }

  get appStarting(): boolean {
    return !this.appRunning && this.hello?.appStarting === true;
  }

  get hostFailure(): HostFailure | null {
    return this.failureKind;
  }

  get hostPresent(): boolean {
    if (this.failureKind === 'missing') return false;
    return this.port !== null || this.failureKind !== null;
  }

  get connected(): boolean {
    return this.port !== null && this.hello !== null;
  }

  onEvent(listener: EventListener): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private emit(event: Envelope) {
    for (const listener of this.listeners) {
      try {
        listener(event);
      } catch {
        // A broken listener must never take down the port.
      }
    }
  }

  private failAll(message: string) {
    for (const [id, pending] of this.pending) {
      clearTimeout(pending.timer);
      pending.reject(new Error(message));
      this.pending.delete(id);
    }
  }

  private clearPort(port: Browser.runtime.Port) {
    if (this.port !== port) return;
    this.port = null;
    this.hello = null;
    this.protocol = 1;
    this.hostSeen = false;
    try {
      port.disconnect();
    } catch {
      // Already gone.
    }
  }

  private attach(port: Browser.runtime.Port) {
    port.onMessage.addListener((message: unknown) => {
      // A stale port must not resolve requests or emit events for a new one.
      if (this.port !== port) return;
      if (!message || typeof message !== 'object') return;
      const envelope = message as Envelope;
      if (!envelope.type) return;
      this.hostSeen = true;
      if (envelope.id) {
        const pending = this.pending.get(envelope.id);
        if (!pending) return;
        this.pending.delete(envelope.id);
        clearTimeout(pending.timer);
        if (envelope.type === 'error') {
          const payload = envelope.payload as { code?: string; message?: string } | undefined;
          const error = new Error(payload?.message || payload?.code || 'host error') as Error & {
            code?: string;
          };
          error.code = payload?.code;
          pending.reject(error);
        } else {
          pending.resolve(envelope.payload);
        }
        return;
      }
      // D7: clear stale appRunning before anyone sees the event.
      if (envelope.type === 'appClosed' || envelope.type === 'disconnected') {
        this.hello = null;
        this.protocol = 1;
      }
      this.emit(envelope);
    });

    port.onDisconnect.addListener(() => {
      // Port-identity guard: drop() or a newer connection already replaced us.
      if (this.port !== port) return;
      const message = browser.runtime.lastError?.message || 'native host disconnected';
      const kind = classifyHostError(message);
      this.lastErrorText = message;
      this.port = null;
      this.connecting = null;
      this.connectingMode = null;
      this.hello = null;
      this.protocol = 1;
      this.hostSeen = false;
      this.failureKind = kind;
      this.failAll(kind === 'unknown' ? BRIDGE_DID_NOT_ANSWER : message);
      const type =
        kind === 'missing' ? 'hostMissing' : kind === 'forbidden' ? 'hostForbidden' : 'disconnected';
      this.emit({ v: 1, type, payload: { message } });
    });
  }

  private sendOn(
    port: Browser.runtime.Port,
    type: string,
    payload: unknown,
    timeoutMs: number,
  ): Promise<unknown> {
    const id = randomId();
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new ProtocolTimeoutError(type));
      }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      try {
        port.postMessage({ v: 1, id, type, payload });
      } catch (error) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(error instanceof Error ? error : new Error(String(error)));
      }
    });
  }

  private send(type: string, payload: unknown, timeoutMs: number): Promise<unknown> {
    const port = this.port;
    if (!port) return Promise.reject(new Error('native host is not connected'));
    return this.sendOn(port, type, payload, timeoutMs);
  }

  private async handshake(
    port: Browser.runtime.Port,
    gen: number,
    passive: boolean,
  ): Promise<{ ack: HelloAck; protocol: number }> {
    // Active hellos omit `passive` entirely and keep the v1 behaviour: the host
    // may launch the app and report `appStarting`. Passive hellos ask the host
    // to connect only to an app that is already reachable.
    const helloPayload = (protocol: number) => ({
      extVersion: browser.runtime.getManifest().version,
      browser: navigator.userAgent.includes('Firefox') ? 'firefox' : 'chromium',
      protocol,
      ...(passive ? { passive: true } : {}),
    });
    let offered = PROTOCOL_VERSION;
    let ack: HelloAck;
    try {
      ack = (await this.sendOn(port, 'hello', helloPayload(offered), HELLO_TIMEOUT_MS)) as HelloAck;
    } catch (error) {
      const code = (error as Error & { code?: string } | null)?.code;
      if (code !== 'PROTOCOL_UNSUPPORTED' || offered <= PROTOCOL_MIN) throw error;
      if (gen !== this.generation || this.port !== port) {
        throw new AppUnavailableError('connection was replaced');
      }
      // An older native host only accepts protocol 1: retry once on the same
      // port and record the negotiated fallback version for this handshake.
      offered = PROTOCOL_MIN;
      ack = (await this.sendOn(port, 'hello', helloPayload(offered), HELLO_TIMEOUT_MS)) as HelloAck;
    }
    if (gen !== this.generation || this.port !== port) {
      throw new AppUnavailableError('connection was replaced');
    }
    return { ack, protocol: negotiateProtocol(ack, offered) };
  }

  /** Throws the classified error and records the host state (never returns). */
  private recordFailure(message: string, code?: string): never {
    this.lastErrorText = message;
    // Host error frames carry a stable code; APP_TIMEOUT/APP_UNAVAILABLE mean
    // the host is fine and the app is not, so keep the host's own wording and
    // code instead of calling the bridge dead (D6).
    if (code === 'APP_TIMEOUT' || code === 'APP_UNAVAILABLE') {
      this.failureKind = 'app';
      const error = new AppUnavailableError(message) as AppUnavailableError & { code?: string };
      error.code = code;
      throw error;
    }
    const kind = classifyHostError(message);
    this.failureKind = kind;
    if (kind === 'missing') throw new HostMissingError(message);
    if (kind === 'forbidden') throw new HostForbiddenError(message);
    throw new AppUnavailableError(BRIDGE_DID_NOT_ANSWER);
  }

  private async open(passive: boolean): Promise<void> {
    const gen = this.generation;
    let port: Browser.runtime.Port;
    try {
      port = browser.runtime.connectNative(HOST_NAME);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      if (gen !== this.generation) throw new AppUnavailableError('connection was replaced');
      this.recordFailure(message);
    }
    if (gen !== this.generation) {
      try {
        port.disconnect();
      } catch {
        // Ignore.
      }
      throw new AppUnavailableError('connection was replaced');
    }
    this.port = port;
    this.attach(port);
    try {
      const { ack, protocol } = await this.handshake(port, gen, passive);
      if (gen !== this.generation || this.port !== port) return;
      this.hello = ack;
      this.protocol = protocol;
      this.lastErrorText = '';
      this.failureKind = null;
      this.hostSeen = true;
    } catch (error) {
      if (gen !== this.generation || this.port !== port) {
        if (this.port !== port) {
          try {
            port.disconnect();
          } catch {
            // Ignore.
          }
        }
        throw error;
      }
      // A host that rejects both protocol 2 and the protocol 1 fallback keeps
      // its own error code so callers can tell it apart from a dead bridge.
      const code = (error as Error & { code?: string })?.code;
      if (code === 'PROTOCOL_UNSUPPORTED') throw error;
      const message = error instanceof Error ? error.message : String(error);
      const kind = classifyHostError(message);
      // missing / forbidden: the host is unusable; unknown / app: the bridge is
      // present, so keep the live port for the next handshake instead of
      // spawning another host process (D6).
      if (kind === 'missing' || kind === 'forbidden') this.clearPort(port);
      this.recordFailure(message, code);
    }
  }

  /** Re-sends hello on an already open port (D2 retry, D7 reconnect). */
  private async rehandshake(passive: boolean): Promise<void> {
    const port = this.port;
    if (!port) return;
    const gen = this.generation;
    try {
      const { ack, protocol } = await this.handshake(port, gen, passive);
      if (gen !== this.generation || this.port !== port) return;
      this.hello = ack;
      this.protocol = protocol;
      this.lastErrorText = '';
      this.failureKind = null;
      this.hostSeen = true;
    } catch (error) {
      if (gen !== this.generation || this.port !== port) throw error;
      const code = (error as Error & { code?: string })?.code;
      if (code === 'PROTOCOL_UNSUPPORTED') throw error;
      const message = error instanceof Error ? error.message : String(error);
      const kind = classifyHostError(message);
      if (kind === 'missing' || kind === 'forbidden') this.clearPort(port);
      this.recordFailure(message, code);
    }
  }

  private track(promise: Promise<void>, mode: ConnectMode): Promise<void> {
    this.connecting = promise;
    this.connectingMode = mode;
    const clear = () => {
      if (this.connecting === promise) {
        this.connecting = null;
        this.connectingMode = null;
      }
    };
    promise.then(clear, clear);
    return promise;
  }

  private ensure(passive: boolean): Promise<void> {
    if (this.port && this.hello?.appRunning === true) return Promise.resolve();
    const current = this.connecting;
    if (current) {
      if (passive || this.connectingMode === 'active') return current;
      // An active caller arrived while a passive handshake was in flight. A
      // passive reply may legitimately say appRunning:false without launching
      // anything, which is not an active answer, so wait for it to settle and
      // then send a real active hello. `track()` replaces `connecting` first
      // so the passive promise's cleanup cannot clear this active attempt.
      const gen = this.generation;
      const promise = (async () => {
        try {
          await current;
        } catch {
          // The passive attempt already recorded its failure; the active
          // attempt below classifies the current state again.
        }
        if (gen !== this.generation) {
          throw new AppUnavailableError('connection was replaced');
        }
        if (this.port && this.hello?.appRunning === true) return;
        if (this.port) await this.rehandshake(false);
        else await this.open(false);
      })();
      return this.track(promise, 'active');
    }
    const promise = this.port ? this.rehandshake(passive) : this.open(passive);
    return this.track(promise, passive ? 'passive' : 'active');
  }

  /** Active hello: may launch the desktop app and reports appStarting (D2). */
  ready(): Promise<void> {
    return this.ensure(false);
  }

  /**
   * Passive hello: the host connects only if the app is already reachable and
   * must not launch it. Used by background auto-connect on browser startup.
   */
  readyPassive(): Promise<void> {
    return this.ensure(true);
  }

  async request<T>(type: string, payload?: unknown, timeoutMs = 45000): Promise<T> {
    await this.ready();
    return (await this.send(type, payload, timeoutMs)) as T;
  }

  /** Passive request: never launches the app, only talks to a running one. */
  async requestPassive<T>(type: string, payload?: unknown, timeoutMs = 15000): Promise<T> {
    await this.readyPassive();
    if (!this.appRunning) throw new AppUnavailableError('the desktop app is not running');
    return (await this.send(type, payload, timeoutMs)) as T;
  }

  drop() {
    this.generation += 1;
    const port = this.port;
    this.port = null;
    this.hello = null;
    this.protocol = 1;
    this.connecting = null;
    this.connectingMode = null;
    this.lastErrorText = '';
    this.failureKind = null;
    this.hostSeen = false;
    this.failAll('connection dropped');
    if (port) {
      try {
        port.disconnect();
      } catch {
        // Already gone.
      }
    }
  }
}

export const native = new NativeClient();

/// A probe is a convenience: the engine extracts the same metadata again when
/// it downloads. Cap it so a slow extractor cannot pin the popup for a minute.
export async function probe(url: string): Promise<ProbeResult> {
  return native.request<ProbeResult>('probe', { url }, PROBE_TIMEOUT_MS);
}

export async function enqueue(request: EnqueueRequest): Promise<{ jobId: number; duplicate?: boolean }> {
  return native.request('enqueue', request, 30000);
}

export async function cancelJob(jobId: number): Promise<void> {
  await native.request('cancel', { jobId }, 15000);
}

export async function listJobs(): Promise<Job[]> {
  const result = await native.request<ListJobsResult>('listJobs', undefined, 15000);
  return result.jobs;
}

export async function revealFile(jobId: number): Promise<void> {
  await native.request('revealFile', { jobId }, 15000);
}

export async function openApp(): Promise<void> {
  await native.request('openApp', undefined, 15000);
}

/** Browser-initiated capture of a completed download (protocol v2 only). */
export async function capture(request: CaptureRequest): Promise<CaptureResult> {
  await native.readyPassive();
  if (!native.appRunning) throw new AppUnavailableError('the desktop app is not running');
  if (native.protocolVersion < 2) {
    throw new AppUnavailableError('browser capture needs a newer Zylra app');
  }
  return (await native.requestPassive<CaptureResult>('capture', request, 25000));
}

export type { Job, JobDoneEvent, JobErrorEvent, ProbeResult };
