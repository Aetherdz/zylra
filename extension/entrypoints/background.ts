import { defineBackground } from 'wxt/utils/define-background';
import { browser } from 'wxt/browser';
import { t, initI18n } from '../lib/i18n';
import { getSettings } from '../lib/settings';
import {
  HostMissingError,
  cancelJob,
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
  { id: 'zylra-audio', preset: 'audio', labelKey: 'audioOnly' },
] as const;

const RECENT_KEY = 'recent';
const RECENT_LIMIT = 8;

function isDownloadable(url: string | undefined): url is string {
  return !!url && /^https?:\/\//i.test(url);
}

function pickUrl(info: { linkUrl?: string; srcUrl?: string; pageUrl?: string }): string | null {
  const candidates = [info.linkUrl, info.srcUrl, info.pageUrl];
  for (const candidate of candidates) {
    if (isDownloadable(candidate)) return candidate;
  }
  // blob:/data: media elements (MSE players) are not fetchable by the engine.
  if (isDownloadable(info.pageUrl)) return info.pageUrl;
  return null;
}

async function buildMenus() {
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
          : item.preset === 'audio'
            ? t('audioOnly')
            : t('best'),
      contexts: ['page', 'link', 'video', 'audio', 'frame'],
    });
  }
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

function broadcastStatus(status: StatusPayload) {
  broadcast({ v: 1, type: 'status', payload: status });
}

function status(): StatusPayload {
  const hello = native.helloInfo;
  const message = native.lastError;
  return {
    connected: !!hello,
    hostMissing: /not found|not installed|forbidden|no such native application/i.test(message),
    hostVersion: hello?.hostVersion ?? '',
    appVersion: hello?.appVersion ?? '',
    protocol: hello?.protocol ?? null,
    lastError: message,
  };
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
    void notify(t('failed'), payload.message.slice(0, 180));
  }
  if (event.type === 'hostMissing' || event.type === 'disconnected') {
    broadcastStatus(status());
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
      return listJobs();
    case 'reveal': {
      await revealFile(request.params.jobId);
      return null;
    }
    case 'openApp': {
      await openApp();
      return null;
    }
    case 'status':
      try {
        await native.ready();
      } catch (error) {
        if (error instanceof HostMissingError) {
          return { ...status(), hostMissing: true, lastError: error.message };
        }
      }
      return status();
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

  browser.runtime.onInstalled.addListener((details) => {
    void buildMenus();
    if (details.reason === 'install') {
      void browser.tabs.create({ url: browser.runtime.getURL('/onboarding.html') });
    }
  });

  browser.runtime.onStartup.addListener(() => {
    void buildMenus();
  });

  browser.contextMenus.onClicked.addListener(async (info) => {
    const url = pickUrl(info);
    if (!url) return;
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
      if (!tab?.url || !isDownloadable(tab.url)) return;
      try {
        await enqueue({ url: tab.url, pageUrl: tab.url, preset: (await getSettings()).defaultPreset });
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
        const missing =
          error instanceof HostMissingError ||
          /not found|not installed|forbidden|no such native application|native messaging host/i.test(
            text,
          );
        const code = missing
          ? 'HOST_MISSING'
          : /did not answer|APP_UNAVAILABLE|not connected|disconnected/i.test(text)
            ? 'APP_UNAVAILABLE'
            : 'UNKNOWN';
        return { ok: false, error: text, code } satisfies BackgroundResponse;
      });
  });

  // Never connect here: a background service worker starts with the browser,
  // and an eager connect would launch the desktop app on every boot. The popup,
  // options and onboarding pages connect on demand.
});

export type { Job };
