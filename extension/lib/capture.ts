import type { CaptureRequest } from './protocol';
import type { Settings } from './settings';

export interface CaptureCandidate {
  url: string;
  finalUrl?: string;
  mime?: string;
  totalBytes?: number;
  fileSize?: number;
  filename?: string;
  referrer?: string;
  byExtensionId?: string;
  id?: number;
}

export type CaptureSkipReason =
  | 'disabled'
  | 'paused'
  | 'unsupported-url'
  | 'own-download'
  | 'excluded'
  | 'html'
  | 'too-small';

export interface CaptureDecision {
  capture: boolean;
  url?: string;
  reason?: CaptureSkipReason;
  /** True when the browser did not report a positive size, so the app must apply minSizeBytes. */
  sizeUnknown?: boolean;
}

export interface CookieLike {
  name: string;
  value: string;
  domain: string;
  path?: string;
  secure?: boolean;
  httpOnly?: boolean;
  session?: boolean;
  expirationDate?: number;
}

/** Upper bound for the extension-supplied minimum size (100 GiB in MB). */
export const MIN_SIZE_LIMIT_MB = 102400;

const MAX_EXCLUSION_PATTERNS = 200;
const MAX_EXCLUSION_LENGTH = 300;
const MAX_COOKIES = 80;
const MAX_COOKIE_HEADER = 8192;
const MAX_REFERRER_LENGTH = 2048;
const MAX_USER_AGENT_LENGTH = 512;
const MAX_FILENAME_LENGTH = 255;

const CONTROL_CHARS = /[\x00-\x1f\x7f]/g;
const INVALID_COOKIE_CHAR = /[\x00-\x1f\x7f;]/;

function isHttpUrl(value: string | undefined): value is string {
  if (typeof value !== 'string' || !value) return false;
  try {
    const parsed = new URL(value);
    return parsed.protocol === 'http:' || parsed.protocol === 'https:';
  } catch {
    return false;
  }
}

function positiveNumber(value: number | undefined): number | undefined {
  return typeof value === 'number' && Number.isFinite(value) && value > 0 ? value : undefined;
}

export function normalizeMinSizeMb(value: unknown): number {
  if (typeof value !== 'number' || !Number.isFinite(value) || value < 0) return 1;
  return Math.min(value, MIN_SIZE_LIMIT_MB);
}

export function minSizeBytes(minSizeMb: number): number {
  return Math.round(minSizeMb * 1024 * 1024);
}

export function normalizeExclusions(raw: unknown): string[] {
  const items = typeof raw === 'string' ? raw.split(/\r?\n/) : Array.isArray(raw) ? raw : [];
  const seen = new Set<string>();
  const result: string[] = [];
  for (const item of items) {
    if (typeof item !== 'string') continue;
    const line = item.trim();
    if (!line || line.startsWith('#')) continue;
    const pattern = line.length > MAX_EXCLUSION_LENGTH ? line.slice(0, MAX_EXCLUSION_LENGTH) : line;
    if (seen.has(pattern)) continue;
    seen.add(pattern);
    result.push(pattern);
    if (result.length >= MAX_EXCLUSION_PATTERNS) break;
  }
  return result;
}

export function isExcluded(url: string, patterns: string[]): boolean {
  if (!isHttpUrl(url)) return false;
  const targetUrl = url.toLowerCase();
  const parsed = new URL(url);
  const host = parsed.hostname.toLowerCase();
  const pathname = parsed.pathname.toLowerCase();

  for (const rawPattern of patterns ?? []) {
    if (typeof rawPattern !== 'string') continue;
    const pattern = rawPattern.trim().toLowerCase();
    if (!pattern) continue;
    if (pattern.startsWith('http://') || pattern.startsWith('https://')) {
      if (targetUrl.startsWith(pattern)) return true;
      continue;
    }
    // File type patterns such as `*.iso` or `*.7z`: a wildcard followed by a
    // single extension with no dot. Multi-label wildcards (`*.example.org`) and
    // path patterns stay host exclusions.
    if (!pattern.includes('/') && pattern.startsWith('*.')) {
      const ext = pattern.slice(2);
      if (/^[a-z0-9]+$/.test(ext)) {
        if (pathname.endsWith('.' + ext)) return true;
        continue;
      }
    }
    const slash = pattern.indexOf('/');
    const hostPart = slash === -1 ? pattern : pattern.slice(0, slash);
    const pathPart = slash === -1 ? '' : pattern.slice(slash);
    const base = hostPart.replace(/^\*?\./, '');
    if (!base) continue;
    if (host !== base && !host.endsWith('.' + base)) continue;
    if (pathPart && !pathname.startsWith(pathPart)) continue;
    return true;
  }
  return false;
}

export function isHtmlMime(mime: string | undefined): boolean {
  if (typeof mime !== 'string') return false;
  const value = mime.trim().toLowerCase();
  return value.startsWith('text/html') || value.startsWith('application/xhtml+xml');
}

export function captureDecision(
  item: CaptureCandidate,
  settings: Pick<
    Settings,
    'captureEnabled' | 'capturePaused' | 'captureMinSizeMb' | 'captureExclusions'
  >,
  options?: { extensionId?: string },
): CaptureDecision {
  if (!settings.captureEnabled) return { capture: false, reason: 'disabled' };
  if (settings.capturePaused) return { capture: false, reason: 'paused' };

  const target = isHttpUrl(item.finalUrl) ? item.finalUrl : isHttpUrl(item.url) ? item.url : undefined;
  if (!target) return { capture: false, reason: 'unsupported-url' };

  if (options?.extensionId && item.byExtensionId === options.extensionId) {
    return { capture: false, reason: 'own-download' };
  }
  if (isExcluded(target, settings.captureExclusions)) {
    return { capture: false, reason: 'excluded' };
  }
  if (isHtmlMime(item.mime)) return { capture: false, reason: 'html' };

  const size = positiveNumber(item.totalBytes) ?? positiveNumber(item.fileSize);
  const minimum = minSizeBytes(normalizeMinSizeMb(settings.captureMinSizeMb));
  if (size !== undefined && minimum > 0 && size < minimum) {
    return { capture: false, reason: 'too-small' };
  }
  return { capture: true, url: target, sizeUnknown: size === undefined };
}

export function domainMatchesHost(cookieDomain: string, host: string): boolean {
  const domain = typeof cookieDomain === 'string' ? cookieDomain.toLowerCase().replace(/^\.+/, '') : '';
  const normalizedHost = typeof host === 'string' ? host.toLowerCase() : '';
  if (!domain || !normalizedHost) return false;
  return normalizedHost === domain || normalizedHost.endsWith('.' + domain);
}

export function filterCookiesForUrl(cookies: CookieLike[], url: string): CookieLike[] {
  if (!isHttpUrl(url)) return [];
  const host = new URL(url).hostname.toLowerCase();
  const nowSeconds = Date.now() / 1000;
  const result: CookieLike[] = [];
  for (const cookie of cookies ?? []) {
    if (result.length >= MAX_COOKIES) break;
    if (!cookie || typeof cookie !== 'object') continue;
    if (typeof cookie.domain !== 'string' || !domainMatchesHost(cookie.domain, host)) continue;
    if (typeof cookie.name !== 'string' || !cookie.name) continue;
    if (typeof cookie.value !== 'string') continue;
    if (INVALID_COOKIE_CHAR.test(cookie.name) || INVALID_COOKIE_CHAR.test(cookie.value)) continue;
    if (
      typeof cookie.expirationDate === 'number' &&
      Number.isFinite(cookie.expirationDate) &&
      cookie.expirationDate <= nowSeconds
    ) {
      continue;
    }
    result.push(cookie);
  }
  return result;
}

export function buildCookieHeader(cookies: CookieLike[], url: string): string {
  let header = '';
  for (const cookie of filterCookiesForUrl(cookies, url)) {
    const next = header ? `${header}; ${cookie.name}=${cookie.value}` : `${cookie.name}=${cookie.value}`;
    if (next.length > MAX_COOKIE_HEADER) break;
    header = next;
  }
  return header;
}

export function sanitizeReferrer(value: string | undefined): string | undefined {
  if (!isHttpUrl(value)) return undefined;
  try {
    const parsed = new URL(value);
    parsed.username = '';
    parsed.password = '';
    parsed.hash = '';
    const serialized = parsed.toString();
    return serialized.length <= MAX_REFERRER_LENGTH ? serialized : undefined;
  } catch {
    return undefined;
  }
}

export function sanitizeUserAgent(value: string | undefined): string | undefined {
  if (typeof value !== 'string' || !value) return undefined;
  const cleaned = value
    .replace(CONTROL_CHARS, ' ')
    .replace(/\s+/g, ' ')
    .trim()
    .slice(0, MAX_USER_AGENT_LENGTH)
    .trim();
  return cleaned || undefined;
}

function sanitizeFilename(value: string | undefined): string | undefined {
  if (typeof value !== 'string' || !value) return undefined;
  const basename = value.split(/[/\\]/).pop() ?? '';
  const cleaned = basename.replace(CONTROL_CHARS, '').trim().slice(0, MAX_FILENAME_LENGTH).trim();
  if (!cleaned || cleaned === '.' || cleaned === '..') return undefined;
  return cleaned;
}

export function buildCaptureRequest(
  url: string,
  candidate: Pick<CaptureCandidate, 'filename' | 'referrer'>,
  context: { cookies?: CookieLike[]; userAgent?: string; minSizeBytes?: number },
): CaptureRequest {
  const request: CaptureRequest = { url };
  const referrer = sanitizeReferrer(candidate.referrer);
  if (referrer) request.referrer = referrer;
  const userAgent = sanitizeUserAgent(context.userAgent);
  if (userAgent) request.userAgent = userAgent;
  const cookie = buildCookieHeader(context.cookies ?? [], url);
  if (cookie) request.cookie = cookie;
  const filename = sanitizeFilename(candidate.filename);
  if (filename) request.filename = filename;
  const minimum = context.minSizeBytes;
  if (typeof minimum === 'number' && Number.isFinite(minimum) && minimum > 0) {
    request.minSizeBytes = minimum;
  }
  return request;
}
