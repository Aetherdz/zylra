import type { Envelope, Job } from './protocol';

export type BackgroundRequest =
  | { scope: 'zylra'; kind: 'request'; method: 'probe'; params: { url: string } }
  | { scope: 'zylra'; kind: 'request'; method: 'enqueue'; params: Record<string, unknown> }
  | { scope: 'zylra'; kind: 'request'; method: 'cancel'; params: { jobId: number } }
  | { scope: 'zylra'; kind: 'request'; method: 'listJobs'; params?: undefined }
  | { scope: 'zylra'; kind: 'request'; method: 'reveal'; params: { jobId: number } }
  | { scope: 'zylra'; kind: 'request'; method: 'openApp'; params?: undefined }
  | { scope: 'zylra'; kind: 'request'; method: 'status'; params?: undefined }
  | { scope: 'zylra'; kind: 'request'; method: 'settingsChanged'; params?: undefined };

export interface StatusPayload {
  connected: boolean;
  hostMissing: boolean;
  hostVersion: string;
  appVersion: string;
  protocol: { min: number; max: number } | null;
  lastError: string;
}

export type BackgroundResponse<T = unknown> =
  | { ok: true; data: T }
  | { ok: false; error: string; code?: 'HOST_MISSING' | 'APP_UNAVAILABLE' | 'UNKNOWN' };

export type BackgroundEvent = { scope: 'zylra'; kind: 'event'; event: Envelope };

export interface RecentItem {
  jobId: number;
  title: string;
  path: string;
  at: number;
}

export type { Job };
