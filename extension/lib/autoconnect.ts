import type { StatusPayload } from './messages';

/** Field-by-field comparison so periodic passive checks stay quiet when unchanged. */
export function statusEqual(
  left: StatusPayload | null | undefined,
  right: StatusPayload | null | undefined,
): boolean {
  if (!left || !right) return left === right;
  return (
    left.connected === right.connected &&
    left.hostPresent === right.hostPresent &&
    left.appRunning === right.appRunning &&
    left.hostMissing === right.hostMissing &&
    left.hostVersion === right.hostVersion &&
    left.appVersion === right.appVersion &&
    left.lastError === right.lastError &&
    Boolean(left.hostForbidden) === Boolean(right.hostForbidden) &&
    Boolean(left.appStarting) === Boolean(right.appStarting) &&
    (left.hostFailure ?? null) === (right.hostFailure ?? null) &&
    (left.protocol?.min ?? null) === (right.protocol?.min ?? null) &&
    (left.protocol?.max ?? null) === (right.protocol?.max ?? null)
  );
}

export interface AutoConnectOptions {
  /** Passive handshake: never launches the desktop app. */
  readyPassive: () => Promise<void>;
  /** Reads the current status from the native client. */
  snapshot: () => StatusPayload;
  /** Last status written to storage/broadcast, if any. */
  lastPublished: () => StatusPayload | null;
  publish: (payload: StatusPayload) => void;
}

export type AutoConnect = () => Promise<StatusPayload | null>;

/**
 * Background auto-connect runner. Concurrent triggers (startup, install,
 * alarm, worker wake) share one handshake, errors are swallowed because the
 * classified failure is carried by `snapshot()`, and subscribers only hear
 * about a status when it actually changed.
 */
export function createAutoConnect(options: AutoConnectOptions): AutoConnect {
  let inFlight: Promise<StatusPayload | null> | null = null;

  const run = async (): Promise<StatusPayload | null> => {
    try {
      await options.readyPassive();
    } catch {
      // The native client records missing/forbidden/unknown for `snapshot()`.
    }
    const current = options.snapshot();
    if (statusEqual(options.lastPublished(), current)) return null;
    options.publish(current);
    return current;
  };

  return () => {
    if (inFlight) return inFlight;
    const promise = run();
    inFlight = promise;
    const clear = () => {
      if (inFlight === promise) inFlight = null;
    };
    promise.then(clear, clear);
    return promise;
  };
}
