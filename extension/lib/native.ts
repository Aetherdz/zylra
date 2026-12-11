import { browser } from 'wxt/browser';
import type { Browser } from 'wxt/browser';
import {
  HOST_NAME,
  PROTOCOL_VERSION,
  type Envelope,
  type HelloAck,
  type Job,
  type JobDoneEvent,
  type JobErrorEvent,
  type ListJobsResult,
  type EnqueueRequest,
  type ProbeResult,
} from './protocol';

export class HostMissingError extends Error {
  constructor(message: string) {
    super(message);
    this.name = 'HostMissingError';
  }
}

export class ProtocolTimeoutError extends Error {
  constructor(type: string) {
    super(`timed out waiting for ${type}`);
    this.name = 'ProtocolTimeoutError';
  }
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

function isMissingHost(message: string): boolean {
  const text = message.toLowerCase();
  return (
    text.includes('not found') ||
    text.includes('not installed') ||
    text.includes('forbidden') ||
    text.includes('no such native application') ||
    text.includes('does not exist')
  );
}

class NativeClient {
  private port: Browser.runtime.Port | null = null;
  private connecting: Promise<void> | null = null;
  private pending = new Map<string, Pending>();
  private listeners = new Set<EventListener>();
  private lastErrorText = '';
  private hello: HelloAck | null = null;

  get lastError(): string {
    return this.lastErrorText;
  }

  get helloInfo(): HelloAck | null {
    return this.hello;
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

  private attach(port: Browser.runtime.Port) {
    port.onMessage.addListener((message: unknown) => {
      if (!message || typeof message !== 'object') return;
      const envelope = message as Envelope;
      if (!envelope.type) return;
      if (envelope.id) {
        const pending = this.pending.get(envelope.id);
        if (!pending) return;
        this.pending.delete(envelope.id);
        clearTimeout(pending.timer);
        if (envelope.type === 'error') {
          const payload = envelope.payload as { code?: string; message?: string } | undefined;
          pending.reject(new Error(payload?.message || payload?.code || 'host error'));
        } else {
          pending.resolve(envelope.payload);
        }
        return;
      }
      this.emit(envelope);
    });

    port.onDisconnect.addListener(() => {
      const message = browser.runtime.lastError?.message || 'native host disconnected';
      this.lastErrorText = message;
      this.port = null;
      this.connecting = null;
      this.hello = null;
      const missing = isMissingHost(message);
      this.failAll(message);
      this.emit({ v: 1, type: missing ? 'hostMissing' : 'disconnected', payload: { message } });
    });
  }

  private async open(): Promise<void> {
    let port: Browser.runtime.Port;
    try {
      port = browser.runtime.connectNative(HOST_NAME);
    } catch (error) {
      const message = error instanceof Error ? error.message : String(error);
      this.lastErrorText = message;
      throw new HostMissingError(message);
    }
    this.port = port;
    this.attach(port);

    try {
      const ack = (await this.send('hello', {
        extVersion: browser.runtime.getManifest().version,
        browser: navigator.userAgent.includes('Firefox') ? 'firefox' : 'chromium',
        protocol: PROTOCOL_VERSION,
      }, 60000)) as HelloAck;
      this.hello = ack;
      this.lastErrorText = '';
    } catch (error) {
      this.port?.disconnect();
      this.port = null;
      const message = error instanceof Error ? error.message : String(error);
      // Chromium reports a missing host as an immediate disconnect, not as a
      // synchronous throw, so classify the message here as well.
      if (isMissingHost(message)) throw new HostMissingError(message);
      throw new Error(`Zylra desktop app did not answer (${message})`);
    }
  }

  async ready(): Promise<void> {
    if (this.port) return;
    if (!this.connecting) {
      this.connecting = this.open().finally(() => {
        this.connecting = null;
      });
    }
    return this.connecting;
  }

  private send(type: string, payload: unknown, timeoutMs: number): Promise<unknown> {
    const port = this.port;
    if (!port) return Promise.reject(new Error('native host is not connected'));
    const id = randomId();
    return new Promise((resolve, reject) => {
      const timer = setTimeout(() => {
        this.pending.delete(id);
        reject(new ProtocolTimeoutError(type));
      }, timeoutMs);
      this.pending.set(id, { resolve, reject, timer });
      try {
        port.postMessage({ v: PROTOCOL_VERSION, id, type, payload });
      } catch (error) {
        clearTimeout(timer);
        this.pending.delete(id);
        reject(error instanceof Error ? error : new Error(String(error)));
      }
    });
  }

  async request<T>(type: string, payload?: unknown, timeoutMs = 45000): Promise<T> {
    await this.ready();
    return (await this.send(type, payload, timeoutMs)) as T;
  }

  drop() {
    this.port?.disconnect();
    this.port = null;
    this.hello = null;
    this.connecting = null;
  }
}

export const native = new NativeClient();

/// A probe is a convenience: the engine extracts the same metadata again when
/// it downloads. Cap it so a slow extractor cannot pin the popup for a minute.
export async function probe(url: string): Promise<ProbeResult> {
  return native.request<ProbeResult>('probe', { url }, 12000);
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

export type { Job, JobDoneEvent, JobErrorEvent, ProbeResult };
