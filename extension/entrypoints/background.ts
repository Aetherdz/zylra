import { defineBackground } from 'wxt/utils/define-background';
import { browser, type Browser } from 'wxt/browser';
import { errorText, t, initI18n } from '../lib/i18n';
import { getSettings } from '../lib/settings';
import {
  buildCaptureRequest,
  captureDecision,
  minSizeBytes,
  normalizeMinSizeMb,
  type CookieLike,
} from '../lib/capture';
import { isDownloadableUrl, pickUrl } from '../lib/download';
import {
  isTikTokMediaUrl,
  isTikTokUrl,
  normalizeTikTokUrl,
  resolveTikTokTabUrl,
} from '../lib/tiktok';
import { createAutoConnect } from '../lib/autoconnect';
import {
  AppUnavailableError,
  capture,
  HostForbiddenError,
  HostMissingError,
  ProtocolTimeoutError,
  cancelJob,
  classifyHostError,
  enqueue,
  listJobs,
  native,
  openApp,
  probe,
  revealFile,
} from '../lib/native';
import type {
  BackgroundEvent,
  BackgroundRequest,
  BackgroundResponse,
  RecentItem,
  StatusPayload,
} from '../lib/messages';
import type { Envelope, Job, JobDoneEvent, JobErrorEvent } from '../lib/protocol';

const MENU_ROOT = 'zylra-root';
const PRESETS = [
  { id: 'zylra-best', preset: 'best', labelKey: 'best' },
  { id: 'zylra-1080', preset: '1080p', labelKey: 'quality' },
  { id: 'zylra-audio', preset: 'audio_mp3', labelKey: 'audioOnly' },
] as const;

const RECENT_KEY = 'recent';
const RECENT_LIMIT = 8;
const STATUS_KEY = 'status';
const AUTOCONNECT_ALARM = 'zylra-autoconnect';
const CAPTURE_AUTH_NOTIFICATION_ID = 'zylra-capture-auth';
/** Fast enough to notice the app, sparse enough not to spawn the host constantly. */
const AUTOCONNECT_PERIOD_MINUTES = 1;

// Serialized: startup, onInstalled, onStartup and settingsChanged can all call
// this at once. Overlapping removeAll/create calls interleave, and the second
// create reuses an id the first one just added (duplicate id zylra-root).
let menuBuild = Promise.resolve();

function buildMenus(): Promise<void> {
  const run = menuBuild.then(async () => {
    await initI18n();
    await browser.contextMenus.removeAll();
    browser.contextMenus.create({
      id: MENU_ROOT,
      title: t('download'),
      contexts: ['page', 'link', 'video', 'audio', 'frame'],
    });
    for (const item of PRESETS) {
      browser.contextMenus.create({
        id: item.id,
        parentId: MENU_ROOT,
        title:
          item.preset === '1080p'
            ? `${t('quality')} · 1080p`
            : item.preset.startsWith('audio')
              ? t('audioOnly')
              : t('best'),
        contexts: ['page', 'link', 'video', 'audio', 'frame'],
      });
    }
  });
  // A failed build must not poison the chain for later calls.
  menuBuild = run.catch(() => {});
  return run;
}

async function notify(title: string, message: string) {
  const settings = await getSettings();
  if (!settings.notifyOnComplete) return;
  try {
    await browser.notifications.create({
      type: 'basic',
      iconUrl: browser.runtime.getURL('/icon/128.png'),
      title,
      message,
    });
  } catch {
    // Notifications are optional; never fail a job because of them.
  }
}

/** Fixed id replaces an earlier auth notice instead of stacking duplicates. */
async function notifyCaptureAuth() {
  try {
    await initI18n();
    await browser.notifications.create(CAPTURE_AUTH_NOTIFICATION_ID, {
      type: 'basic',
      iconUrl: browser.runtime.getURL('/icon/128.png'),
      title: t('captureAuthTitle'),
      message: t('captureAuthBody'),
    });
  } catch {
    // Notifications are optional; never fail a download because of them.
  }
}

async function handleCapturedDownload(item: Browser.downloads.DownloadItem) {
  try {
    const settings = await getSettings();
    if (!settings.captureEnabled) return;
    const candidate = {
      id: item.id,
      url: item.url,
      finalUrl: item.finalUrl,
      mime: item.mime,
      totalBytes: item.totalBytes,
      fileSize: item.fileSize,
      filename: item.filename,
      referrer: item.referrer,
      byExtensionId: item.byExtensionId,
    };
    const decision = captureDecision(candidate, settings, {
      extensionId: browser.runtime.id,
    });
    if (!decision.capture || !decision.url) return;

    let cookies: CookieLike[] = [];
    try {
      if (browser.cookies) {
        cookies = await browser.cookies.getAll({ url: decision.url });
      }
    } catch {
      // Cookies are optional; a download without them can still be captured.
    }
    const min = minSizeBytes(normalizeMinSizeMb(settings.captureMinSizeMb));
    const request = buildCaptureRequest(
      decision.url,
      { filename: item.filename, referrer: item.referrer },
      {
        cookies,
        userAgent: typeof navigator !== 'undefined' ? navigator.userAgent : undefined,
        minSizeBytes: min > 0 ? min : undefined,
      },
    );
    let result;
    try {
      result = await capture(request);
    } catch {
      // App unavailable, older app/protocol or timeout: leave the browser download alone.
      return;
    }
    if (!result.captured) {
      if (result.reason === 'html' || result.reason === 'auth') {
        await notifyCaptureAuth();
      }
      return;
    }
    if (result.duplicate) {
      // Zylra already has this URL active in its queue. Keep the browser
      // download so the user still gets the file, and explain why.
      await notify(t('appName'), t('duplicate'));
      return;
    }
    // Only cancel the browser download once Zylra confirmed the capture.
    try {
      await browser.downloads.cancel(item.id);
    } catch {
      // The download may already have completed or been cancelled by the user.
    }
    try {
      await browser.downloads.erase({ id: item.id });
    } catch {
      // Removing the history entry is best effort.
    }
  } catch {
    // A capture failure must never break background features.
  }
}

let captureListenerAttached = false;

function attachCaptureListener() {
  if (captureListenerAttached) return;
  try {
    if (!browser.downloads?.onCreated) return;
    browser.downloads.onCreated.addListener((item) => {
      void handleCapturedDownload(item);
    });
    captureListenerAttached = true;
  } catch {
    // The downloads API is unavailable until the optional permission is granted.
  }
}

async function pushRecent(item: RecentItem) {
  const stored = await browser.storage.local.get(RECENT_KEY);
  const list = (stored?.[RECENT_KEY] as RecentItem[] | undefined) ?? [];
  const next = [item, ...list.filter((entry) => entry.jobId !== item.jobId)].slice(0, RECENT_LIMIT);
  await browser.storage.local.set({ [RECENT_KEY]: next });
}

function broadcast(event: Envelope) {
  const message: BackgroundEvent = { scope: 'zylra', kind: 'event', event };
  browser.runtime.sendMessage(message).catch(() => {
    // No popup is open.
  });
}

type SessionArea = {
  get(key: string): Promise<Record<string, unknown>>;
  set(items: Record<string, unknown>): Promise<void>;
};

function sessionArea(): SessionArea | null {
  try {
    const area = (browser.storage as unknown as { session?: SessionArea }).session;
    return area ?? null;
  } catch {
    return null;
  }
}

let cachedStatus: StatusPayload | null = null;

// Last status for instant paint after a worker restart (D11). The queue is
// never persisted as job ids: `listJobs` asks the app (the source of truth).
const hydration = (async () => {
  try {
    const area = sessionArea();
    if (!area) return;
    const stored = await area.get(STATUS_KEY);
    const value = stored?.[STATUS_KEY];
    if (value && typeof value === 'object') cachedStatus = value as StatusPayload;
  } catch {
    // Session storage is optional.
  }
})();

function status(): StatusPayload {
  const hello = native.helloInfo;
  const message = native.lastError;
  const kind = native.hostFailure ?? (message ? classifyHostError(message) : null);
  return {
    connected: native.connected,
    hostPresent: native.hostPresent,
    appRunning: native.appRunning,
    hostMissing: kind === 'missing',
    hostVersion: hello?.hostVersion ?? '',
    appVersion: hello?.appVersion ?? '',
    protocol: hello?.protocol ?? null,
    lastError: message,
    hostForbidden: kind === 'forbidden',
    appStarting: native.appStarting,
    hostFailure: kind,
  };
}

function rememberStatus(payload: StatusPayload) {
  cachedStatus = payload;
  const area = sessionArea();
  if (!area) return;
  void area.set({ [STATUS_KEY]: payload }).catch(() => {
    // Never fail a status request over storage.
  });
}

function commitStatus(payload: StatusPayload) {
  rememberStatus(payload);
  broadcast({ v: 1, type: 'status', payload });
}

function publishStatus(): StatusPayload {
  const payload = status();
  commitStatus(payload);
  return payload;
}

const autoConnect = createAutoConnect({
  readyPassive: () => native.readyPassive(),
  snapshot: status,
  lastPublished: () => cachedStatus,
  publish: commitStatus,
});

async function ensureAutoConnectAlarm() {
  try {
    const alarms = await browser.alarms.getAll();
    if (alarms.some((alarm) => alarm.name === AUTOCONNECT_ALARM)) return;
    await browser.alarms.create(AUTOCONNECT_ALARM, {
      periodInMinutes: AUTOCONNECT_PERIOD_MINUTES,
    });
  } catch {
    // Alarms are a recovery aid; startup and lifecycle handshakes still run.
  }
}

async function startAutoConnect() {
  await hydration;
  await ensureAutoConnectAlarm();
  await autoConnect();
}

function kickAutoConnect() {
  void startAutoConnect().catch(() => {
    // Passive auto-connect is best effort; `status()` carries any failure.
  });
}

native.onEvent((event) => {
  if (event.type === 'jobDone') {
    const payload = event.payload as JobDoneEvent;
    void notify(t('completed'), payload.title || t('appName'));
    void pushRecent({
      jobId: payload.jobId,
      title: payload.title,
      path: payload.path,
      at: Date.now(),
    });
  } else if (event.type === 'jobError') {
    const payload = event.payload as JobErrorEvent;
    void notify(t('failed'), errorText(payload.code, payload.message, 180));
  }
  if (
    event.type === 'hostMissing' ||
    event.type === 'hostForbidden' ||
    event.type === 'disconnected' ||
    event.type === 'appClosed'
  ) {
    publishStatus();
  }
  broadcast(event);
});

async function handleRequest(request: BackgroundRequest): Promise<unknown> {
  switch (request.method) {
    case 'probe':
      return probe(request.params.url);
    case 'enqueue':
      return enqueue(request.params as never);
    case 'cancel': {
      await cancelJob(request.params.jobId);
      return null;
    }
    case 'listJobs':
      // Queue jobs live in the app (source of truth), never persisted here.
      return listJobs();
    case 'reveal': {
      await revealFile(request.params.jobId);
      return null;
    }
    case 'openApp': {
      await openApp();
      return null;
    }
    case 'status': {
      try {
        await native.ready();
      } catch {
        // `status()` carries the classified failure (missing/forbidden/unknown).
      }
      return publishStatus();
    }
    case 'cachedStatus': {
      await hydration;
      return cachedStatus ?? status();
    }
    case 'reconnect': {
      native.drop();
      try {
        await native.ready();
      } catch {
        // `status()` carries the classified failure.
      }
      return publishStatus();
    }
    case 'settingsChanged':
      await initI18n();
      await buildMenus();
      return null;
    default:
      throw new Error('unknown method');
  }
}

export default defineBackground(() => {
  void buildMenus();
  kickAutoConnect();
  attachCaptureListener();

  try {
    browser.permissions.onAdded.addListener(() => {
      attachCaptureListener();
    });
  } catch {
    // Optional permissions are best effort.
  }

  browser.runtime.onInstalled.addListener((details) => {
    void buildMenus();
    kickAutoConnect();
    if (details.reason === 'install') {
      void browser.tabs.create({ url: browser.runtime.getURL('/onboarding.html') });
    }
  });

  browser.runtime.onStartup.addListener(() => {
    void buildMenus();
    kickAutoConnect();
  });

  browser.alarms.onAlarm.addListener((alarm) => {
    if (alarm.name !== AUTOCONNECT_ALARM) return;
    kickAutoConnect();
  });

  browser.contextMenus.onClicked.addListener(async (info, tab) => {
    const picked = pickUrl(info);
    if (!picked) return;
    let url = picked;
    const explicitLink = isDownloadableUrl(info.linkUrl);
    if (isTikTokUrl(url) && !isTikTokMediaUrl(url) && !explicitLink) {
      const active = await resolveTikTokTabUrl(tab?.id, url);
      if (active) url = active;
    }
    const preset = PRESETS.find((item) => item.id === info.menuItemId)?.preset ?? 'best';
    const settings = await getSettings();
    try {
      const result = await enqueue({
        url,
        pageUrl: info.pageUrl,
        preset,
        playlist: settings.defaultPlaylist,
      });
      if (result.duplicate) {
        await notify(t('appName'), t('duplicate'));
      }
    } catch (error) {
      await notify(t('failed'), error instanceof Error ? error.message : String(error));
    }
  });

  browser.commands.onCommand.addListener((command) => {
    if (command !== 'analyze-page') return;
    void (async () => {
      const [tab] = await browser.tabs.query({ active: true, currentWindow: true });
      if (!tab?.url || !isDownloadableUrl(tab.url)) return;
      try {
        const resolved = await resolveTikTokTabUrl(tab.id, tab.url);
        const url = resolved ?? normalizeTikTokUrl(tab.url) ?? tab.url;
        const settings = await getSettings();
        await enqueue({
          url,
          pageUrl: tab.url,
          preset: settings.defaultPreset,
          playlist: settings.defaultPlaylist,
          title: (tab.title ?? '').trim(),
        });
      } catch {
        // The popup shows the real error state on click.
      }
    })();
  });

  // Returning a Promise keeps the channel open in both Chrome 99+ and Firefox;
  // `sendResponse` + `return true` is not honoured by Firefox.
  browser.runtime.onMessage.addListener((message) => {
    if (!message || typeof message !== 'object') return undefined;
    const request = message as BackgroundRequest;
    if (request.scope !== 'zylra' || request.kind !== 'request') return undefined;
    return handleRequest(request)
      .then((data) => ({ ok: true, data }) satisfies BackgroundResponse)
      .catch((error: unknown) => {
        const text = error instanceof Error ? error.message : String(error);
        const hostCode = (error as { code?: string }).code;
        let code:
          | 'HOST_MISSING'
          | 'HOST_FORBIDDEN'
          | 'BRIDGE_UNKNOWN'
          | 'APP_UNAVAILABLE'
          | 'UNKNOWN' = 'UNKNOWN';
        if (error instanceof HostMissingError) code = 'HOST_MISSING';
        else if (error instanceof HostForbiddenError) code = 'HOST_FORBIDDEN';
        else if (hostCode === 'APP_UNAVAILABLE' || hostCode === 'APP_TIMEOUT') {
          code = 'APP_UNAVAILABLE';
        } else if (/bridge did not answer/i.test(text)) code = 'BRIDGE_UNKNOWN';
        else if (error instanceof AppUnavailableError) code = 'BRIDGE_UNKNOWN';
        else if (error instanceof ProtocolTimeoutError) code = 'APP_UNAVAILABLE';
        else if (/APP_UNAVAILABLE|APP_TIMEOUT|not connected|disconnected/i.test(text)) {
          code = 'APP_UNAVAILABLE';
        } else if (classifyHostError(text) === 'missing') code = 'HOST_MISSING';
        else if (classifyHostError(text) === 'forbidden') code = 'HOST_FORBIDDEN';
        return { ok: false, error: text, code } satisfies BackgroundResponse;
      });
  });

  // Background auto-connect uses the passive hello (`native.readyPassive`):
  // the host connects only to an app that is already reachable and never
  // launches it on browser boot. Worker startup, install/update, browser
  // startup and a one-minute alarm recover the bridge without user clicks,
  // including after host install, disconnect or app close. The popup and
  // options pages still call active `native.ready()`, which may launch the
  // app and report `appStarting`. NativeClient itself stays lazy after a
  // disconnect (D11); only this background alarm re-handshakes periodically.
});

export type { Job };
