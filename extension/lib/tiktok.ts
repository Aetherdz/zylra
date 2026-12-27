import { browser } from 'wxt/browser';

export type TikTokKind =
  | 'video'
  | 'photo'
  | 'short'
  | 'live'
  | 'profile'
  | 'feed'
  | 'other';

export interface TikTokLink {
  kind: TikTokKind;
  id: string;
  url: string;
}

const TRACKING_PARAMS = new Set([
  'is_from_webapp',
  'sender_device',
  'sender_web_id',
  'web_id',
  '_r',
  '_t',
  '_d',
  'checksum',
  'share_app_id',
  'share_item_id',
  'share_link_id',
  'share_id',
  'timestamp',
  'u_code',
  'iid',
  'with_sec_did',
  'sec_uid',
  'lang',
  'language',
  'is_copy_url',
  'referer_url',
  'enter_from',
  'from_webapp',
  'embed_source',
  'region',
  'app_id',
  'app_name',
  'device_id',
  'device_platform',
  'sec_user_id',
  'sec_device_id',
]);

function isTrackingParam(name: string): boolean {
  const key = name.toLowerCase();
  return key.startsWith('utm_') || TRACKING_PARAMS.has(key);
}

function isTikTokHostname(hostname: string): boolean {
  const host = hostname.toLowerCase();
  return host === 'tiktok.com' || host.endsWith('.tiktok.com');
}

function classifyTikTokPath(
  hostname: string,
  pathname: string,
): { kind: TikTokKind; id: string } {
  const host = hostname.toLowerCase();
  if (host === 'vm.tiktok.com' || host === 'vt.tiktok.com') {
    const match = /^\/([A-Za-z0-9_-]+)$/.exec(pathname);
    return match?.[1]
      ? { kind: 'short', id: match[1] }
      : { kind: 'other', id: '' };
  }
  const shortPath = /^\/t\/([A-Za-z0-9_-]+)$/.exec(pathname);
  if (shortPath?.[1]) return { kind: 'short', id: shortPath[1] };

  const userMedia = /^\/@[^/]+\/(video|photo)\/(\d+)$/.exec(pathname);
  if (userMedia?.[1] && userMedia[2]) {
    return {
      kind: userMedia[1] === 'photo' ? 'photo' : 'video',
      id: userMedia[2],
    };
  }
  const videoPath = /^\/video\/(\d+)$/.exec(pathname);
  if (videoPath?.[1]) return { kind: 'video', id: videoPath[1] };

  const mobile = /^\/v\/(\d+)(?:\.html)?$/.exec(pathname);
  if (mobile?.[1]) return { kind: 'video', id: mobile[1] };

  const embed = /^\/embed\/(?:v\d+\/)?(\d+)$/.exec(pathname);
  if (embed?.[1]) return { kind: 'video', id: embed[1] };

  if (/^\/@[^/]+\/live$/.test(pathname)) return { kind: 'live', id: '' };
  if (/^\/@[^/]+$/.test(pathname)) return { kind: 'profile', id: '' };

  if (
    pathname === '/' ||
    pathname === '/foryou' ||
    pathname === '/following' ||
    pathname === '/friends' ||
    pathname === '/explore' ||
    pathname === '/discover' ||
    pathname === '/trending' ||
    pathname === '/live'
  ) {
    return { kind: 'feed', id: '' };
  }
  return { kind: 'other', id: '' };
}

function parseTikTokUrl(raw: string | null | undefined): TikTokLink | null {
  if (!raw) return null;
  let parsed: URL;
  try {
    parsed = new URL(raw);
  } catch {
    return null;
  }
  if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') return null;
  if (parsed.username || parsed.password) return null;
  if (!isTikTokHostname(parsed.hostname)) return null;

  const params = new URLSearchParams(parsed.search);
  for (const key of [...params.keys()]) {
    if (isTrackingParam(key)) params.delete(key);
  }
  let pathname = parsed.pathname.replace(/\/+$/, '');
  if (!pathname) pathname = '/';
  const query = params.toString();
  const url = `${parsed.origin}${pathname}${query ? `?${query}` : ''}`;
  const { kind, id } = classifyTikTokPath(parsed.hostname, pathname);
  return { kind, id, url };
}

/** Identifies a TikTok URL. Returns null for other sites and invalid links. */
export function classifyTikTokUrl(
  raw: string | null | undefined,
): TikTokLink | null {
  return parseTikTokUrl(raw);
}

/** Canonical TikTok URL with tracking parameters, hash and trailing slash removed. */
export function normalizeTikTokUrl(
  raw: string | null | undefined,
): string | null {
  return parseTikTokUrl(raw)?.url ?? null;
}

export function isTikTokUrl(raw: string | null | undefined): boolean {
  return parseTikTokUrl(raw) !== null;
}

export function isTikTokMediaKind(
  kind: string | null | undefined,
): boolean {
  return (
    kind === 'video' ||
    kind === 'photo' ||
    kind === 'short' ||
    kind === 'live'
  );
}

/** True for links that point at a reel, photo post, live stream or short link. */
export function isTikTokMediaUrl(raw: string | null | undefined): boolean {
  const link = parseTikTokUrl(raw);
  return !!link && isTikTokMediaKind(link.kind);
}

interface Box {
  left: number;
  top: number;
  right: number;
  bottom: number;
}

/**
 * Reads the active TikTok reel from the page. Kept self-contained because
 * `resolveTikTokTabUrl` injects this exact function into the active tab via
 * `browser.scripting.executeScript`: it must not reference module helpers.
 */
export function extractTikTokMediaLinkInPage(
  doc?: Document,
  loc?: Location,
): string {
  const documentRef = doc ?? document;
  const locationRef = loc ?? location;
  const baseHref = locationRef?.href ?? '';
  const intersection = (first: Box, second: Box): Box | null => {
    const left = Math.max(first.left, second.left);
    const top = Math.max(first.top, second.top);
    const right = Math.min(first.right, second.right);
    const bottom = Math.min(first.bottom, second.bottom);
    return right > left && bottom > top ? { left, top, right, bottom } : null;
  };
  const area = (box: Box): number =>
    Math.max(0, box.right - box.left) * Math.max(0, box.bottom - box.top);

  const tracking = new Set([
    'is_from_webapp',
    'sender_device',
    'sender_web_id',
    'web_id',
    '_r',
    '_t',
    '_d',
    'checksum',
    'share_app_id',
    'share_item_id',
    'share_link_id',
    'share_id',
    'timestamp',
    'u_code',
    'iid',
    'with_sec_did',
    'sec_uid',
    'lang',
    'language',
    'is_copy_url',
    'referer_url',
    'enter_from',
    'from_webapp',
    'embed_source',
    'region',
    'app_id',
    'app_name',
    'device_id',
    'device_platform',
    'sec_user_id',
    'sec_device_id',
  ]);
  const isTracking = (name: string): boolean => {
    const key = name.toLowerCase();
    return key.startsWith('utm_') || tracking.has(key);
  };
  const classify = (
    raw: string | null | undefined,
  ): { kind: string; url: string } | null => {
    if (!raw) return null;
    let parsed: URL;
    try {
      parsed = new URL(raw, baseHref || undefined);
    } catch {
      return null;
    }
    if (parsed.protocol !== 'http:' && parsed.protocol !== 'https:') {
      return null;
    }
    if (parsed.username || parsed.password) return null;
    const host = parsed.hostname.toLowerCase();
    if (!(host === 'tiktok.com' || host.endsWith('.tiktok.com'))) {
      return null;
    }
    const params = new URLSearchParams(parsed.search);
    for (const key of [...params.keys()]) {
      if (isTracking(key)) params.delete(key);
    }
    let pathname = parsed.pathname.replace(/\/+$/, '');
    if (!pathname) pathname = '/';
    const query = params.toString();
    const url = `${parsed.origin}${pathname}${query ? `?${query}` : ''}`;

    let kind = 'other';
    if (host === 'vm.tiktok.com' || host === 'vt.tiktok.com') {
      if (/^\/[A-Za-z0-9_-]+$/.test(pathname)) kind = 'short';
    } else if (/^\/t\/[A-Za-z0-9_-]+$/.test(pathname)) {
      kind = 'short';
    } else if (/^\/@[^/]+\/(video|photo)\/\d+$/.test(pathname)) {
      kind = /\/photo\//.test(pathname) ? 'photo' : 'video';
    } else if (/^\/video\/\d+$/.test(pathname)) {
      kind = 'video';
    } else if (/^\/v\/\d+(?:\.html)?$/.test(pathname)) {
      kind = 'video';
    } else if (/^\/embed\/(?:v\d+\/)?\d+$/.test(pathname)) {
      kind = 'video';
    } else if (/^\/@[^/]+\/live$/.test(pathname)) {
      kind = 'live';
    } else if (
      pathname === '/' ||
      pathname === '/foryou' ||
      pathname === '/following' ||
      pathname === '/friends' ||
      pathname === '/explore' ||
      pathname === '/discover' ||
      pathname === '/trending' ||
      pathname === '/live'
    ) {
      kind = 'feed';
    } else if (/^\/@[^/]+$/.test(pathname)) {
      kind = 'profile';
    }
    return { kind, url };
  };
  const isMedia = (kind: string): boolean =>
    kind === 'video' ||
    kind === 'photo' ||
    kind === 'short' ||
    kind === 'live';
  const toBox = (element: Element | null | undefined): Box | null => {
    if (!element) return null;
    try {
      const rect = element.getBoundingClientRect();
      const left = Number(rect.left) || 0;
      const top = Number(rect.top) || 0;
      const right =
        Number(rect.right) || left + (Number(rect.width) || 0);
      const bottom =
        Number(rect.bottom) || top + (Number(rect.height) || 0);
      return { left, top, right, bottom };
    } catch {
      return null;
    }
  };

  const current = classify(baseHref);
  if (current && isMedia(current.kind)) return current.url;

  const canonical = documentRef.querySelectorAll('link[href]');
  for (let index = 0; index < canonical.length; index += 1) {
    const link = canonical[index] as HTMLLinkElement | undefined;
    if (!link) continue;
    const rel = (link.getAttribute('rel') ?? '').toLowerCase().split(/\s+/);
    if (!rel.includes('canonical')) continue;
    const classified = classify(link.getAttribute('href'));
    if (classified && isMedia(classified.kind)) return classified.url;
  }

  const metas = documentRef.querySelectorAll('meta');
  for (let index = 0; index < metas.length; index += 1) {
    const meta = metas[index] as HTMLMetaElement | undefined;
    if (!meta) continue;
    const property = (
      meta.getAttribute('property') ??
      meta.getAttribute('name') ??
      ''
    ).toLowerCase();
    if (property !== 'og:url') continue;
    const classified = classify(meta.getAttribute('content'));
    if (classified && isMedia(classified.kind)) return classified.url;
  }

  const view = documentRef.defaultView;
  const viewportWidth = view?.innerWidth || 1024;
  const viewportHeight = view?.innerHeight || 768;
  const viewport: Box = {
    left: 0,
    top: 0,
    right: viewportWidth,
    bottom: viewportHeight,
  };
  const videos: Array<{ element: Element; rect: Box }> = [];
  const videoNodes = documentRef.querySelectorAll('video');
  for (let index = 0; index < videoNodes.length; index += 1) {
    const element = videoNodes[index];
    if (!element) continue;
    const rect = toBox(element);
    if (rect) videos.push({ element, rect });
  }

  let bestUrl = '';
  let bestScore = -1;
  const anchors = documentRef.querySelectorAll('a[href]');
  for (let index = 0; index < anchors.length; index += 1) {
    const anchor = anchors[index];
    if (!anchor) continue;
    const link = classify(anchor.getAttribute('href'));
    if (!link || !isMedia(link.kind)) continue;

    const anchorRect = toBox(anchor);
    let container: Element | null = null;
    try {
      container = anchor.closest('[data-e2e="recommend-list-item-container"]');
    } catch {
      container = null;
    }
    const containerRect = toBox(container);
    const rect =
      (anchorRect && area(anchorRect) > 0 ? anchorRect : null) ??
      (containerRect && area(containerRect) > 0 ? containerRect : null) ??
      anchorRect;
    if (!rect) continue;

    const visible = intersection(rect, viewport);
    const visibleArea = visible ? area(visible) : 0;
    let videoOverlap = 0;
    let playing = false;
    for (const video of videos) {
      let inContainer = false;
      if (container) {
        try {
          inContainer = container.contains(video.element);
        } catch {
          inContainer = false;
        }
      }
      const overlapBox = visible ? intersection(visible, video.rect) : null;
      const overlap = overlapBox ? area(overlapBox) : 0;
      if (overlap > 0 || inContainer) {
        videoOverlap += overlap;
        if (overlap > 0) {
          const element = video.element as HTMLVideoElement;
          if (element.paused === false) playing = true;
        }
      }
    }
    const score =
      visibleArea * 2 +
      videoOverlap * 2 +
      (playing ? viewportWidth * viewportHeight : 0);
    if (score > bestScore) {
      bestScore = score;
      bestUrl = link.url;
    }
  }
  return bestUrl;
}

interface TikTokScripting {
  executeScript?: (details: {
    target: { tabId: number };
    func: typeof extractTikTokMediaLinkInPage;
  }) => Promise<Array<{ result?: unknown }>>;
}

/**
 * Resolves the TikTok link for a tab. Direct media links are normalized
 * without touching the page; feed/profile pages ask the active tab for the
 * reel currently on screen. Returns null when the tab is not TikTok or the
 * page cannot be reached.
 */
export async function resolveTikTokTabUrl(
  tabId: number | undefined,
  rawUrl: string | undefined,
): Promise<string | null> {
  if (!rawUrl) return null;
  const link = parseTikTokUrl(rawUrl);
  if (!link) return null;
  if (isTikTokMediaKind(link.kind)) return link.url;
  if (tabId === undefined) return null;

  const scripting = (browser as unknown as { scripting?: TikTokScripting } | undefined)
    ?.scripting;
  if (!scripting || typeof scripting.executeScript !== 'function') return null;

  let timer: ReturnType<typeof setTimeout> | undefined;
  try {
    const injection = scripting.executeScript({
      target: { tabId },
      func: extractTikTokMediaLinkInPage,
    });
    const results = await Promise.race([
      injection,
      new Promise<undefined>((resolve) => {
        timer = setTimeout(() => resolve(undefined), 2000);
      }),
    ]);
    const result = results?.[0]?.result;
    if (typeof result !== 'string' || !result) return null;
    return normalizeTikTokUrl(result);
  } catch {
    return null;
  } finally {
    if (timer !== undefined) clearTimeout(timer);
  }
}
