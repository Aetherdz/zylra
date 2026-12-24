/** Wire protocol shared with the Zylra native host (`native-host/`). */

export const PROTOCOL_VERSION = 2;
export const PROTOCOL_MIN = 1;
export const HOST_NAME = 'com.zylra.bridge';

export interface Envelope<T = unknown> {
  v: 1;
  /** Present on requests and responses, absent on events. */
  id?: string;
  type: string;
  payload?: T;
}

export interface ProbeFormat {
  formatId: string;
  label: string;
  kind: 'video' | 'audio' | 'combined';
  height?: number | null;
  ext: string;
  vcodec: string;
  acodec: string;
  tbrKbps?: number | null;
  filesizeBytes?: number | null;
  language?: string;
}

export interface ProbeResult {
  url: string;
  engine: 'ytdlp' | 'idm';
  title: string;
  extractor: string;
  thumbnail: string;
  duration: string;
  formats: ProbeFormat[];
}

export type JobState =
  | 'queued'
  | 'downloading'
  | 'paused'
  | 'completed'
  | 'error'
  | 'expanding';

export interface Job {
  jobId: number;
  url: string;
  title: string;
  state: JobState | string;
  percent: number;
  speed: string;
  eta: string;
  filename: string;
  preset: string;
  downloadedBytes: number;
  totalBytes: number;
  speedBps: number;
  error: string;
  errorCode?: string;
  createdAt: number;
}

export interface EnqueueRequest {
  url: string;
  pageUrl?: string;
  preset: string;
  formatId?: string;
  audioFormatId?: string;
  playlist?: 'item' | 'all';
  title?: string;
}

export interface HelloAck {
  appVersion: string;
  protocol: { min: number; max: number };
  appRunning: boolean;
  hostVersion: string;
  /** Additive host field: the app is starting after a launch we triggered. */
  appStarting?: boolean;
}

export interface ListJobsResult {
  jobs: Job[];
}

export interface JobDoneEvent {
  jobId: number;
  path: string;
  title: string;
}

export interface JobErrorEvent {
  jobId: number;
  message: string;
  code?: string;
  title: string;
}

export interface CaptureRequest {
  url: string;
  referrer?: string;
  userAgent?: string;
  cookie?: string;
  filename?: string;
  minSizeBytes?: number;
}

export type CaptureReason = 'html' | 'auth' | 'too_small' | 'invalid' | 'unavailable';

export interface CaptureResult {
  captured: boolean;
  reason?: CaptureReason;
  jobId?: number;
  duplicate?: boolean;
  fileName?: string;
  sizeBytes?: number;
  message?: string;
}
