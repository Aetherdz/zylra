import { browser } from 'wxt/browser';
import {
  applyDirection,
  errorText,
  fillLanguageOptions,
  initI18n,
  isExtensionLanguage,
  t,
} from '../../lib/i18n';
import {
  PRESET_OPTIONS,
  getSettings,
  isPreset,
  saveSettings,
  type ExtensionLanguage,
  type Settings,
} from '../../lib/settings';
import { isDownloadableUrl, resolveChoice } from '../../lib/download';
import { normalizeTikTokUrl, resolveTikTokTabUrl } from '../../lib/tiktok';
import { humanBytes, humanDuration, shortError } from '../../lib/format';
import type {
  BackgroundEvent,
  BackgroundResponse,
  RecentItem,
  StatusPayload,
} from '../../lib/messages';
import type {
  Envelope,
  Job,
  JobDoneEvent,
  JobErrorEvent,
  ProbeFormat,
  ProbeResult,
} from '../../lib/protocol';

const RECENT_KEY = 'recent';

function el<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`missing element: ${id}`);
  return node as T;
}

const dom = {
  statusPill: el<HTMLElement>('status-pill'),
  statusDot: el<HTMLSpanElement>('status-dot'),
  statusLabel: el<HTMLElement>('status-label'),
  language: el<HTMLSelectElement>('language'),
  notice: el<HTMLElement>('notice'),
  noticeTitle: el<HTMLElement>('notice-title'),
  noticeBody: el<HTMLElement>('notice-body'),
  noticeCommand: el<HTMLElement>('notice-command'),
  noticeCode: el<HTMLElement>('notice-command').querySelector('code') as HTMLElement,
  retry: el<HTMLButtonElement>('btn-retry'),
  more: el<HTMLButtonElement>('btn-more'),
  target: el<HTMLElement>('target'),
  thumb: el<HTMLImageElement>('thumb'),
  title: el<HTMLElement>('title'),
  subtitle: el<HTMLElement>('subtitle'),
  qualityLabel: el<HTMLElement>('quality-label'),
  audioLabel: el<HTMLElement>('audio-label'),
  quality: el<HTMLSelectElement>('quality'),
  audio: el<HTMLSelectElement>('audio'),
  playlistField: el<HTMLElement>('playlist-field'),
  playlistLabel: el<HTMLElement>('playlist-label'),
  download: el<HTMLButtonElement>('btn-download'),
  hint: el<HTMLElement>('hint'),
  skeleton: el<HTMLElement>('skeleton'),
  jobs: el<HTMLUListElement>('jobs'),
  jobsEmpty: el<HTMLElement>('jobs-empty'),
  jobsHeading: el<HTMLElement>('jobs-heading'),
  jobsCount: el<HTMLElement>('jobs-count'),
  recentSection: el<HTMLElement>('recent-section'),
  recent: el<HTMLUListElement>('recent'),
  recentHeading: el<HTMLElement>('recent-heading'),
  capture: el<HTMLButtonElement>('btn-capture'),
  settings: el<HTMLButtonElement>('btn-settings'),
  openApp: el<HTMLButtonElement>('btn-open-app'),
  foot: el<HTMLElement>('foot-text'),
  toast: el<HTMLElement>('toast'),
};

let pageUrl = '';
let pageTitle = '';
let pageIsPlaylist = false;
let appliedLanguage: 'auto' | ExtensionLanguage = 'auto';
let probeResult: ProbeResult | null = null;
let jobs = new Map<number, Job>();
let renderQueued = false;
let toastTimer: ReturnType<typeof setTimeout> | null = null;
let probing = false;
let startPollTimer: number | null = null;
let startPollSince = 0;
let jobsPollTimer: number | null = null;
let enqueueing = false;

type NoticeKind =
  | 'starting'
  | 'hostMissing'
  | 'hostForbidden'
  | 'bridgeNotAnswering'
  | 'appUnavailable'
  | 'probe'
  | null;
let noticeKind: NoticeKind = null;

/// A probe result is reusable for the actual download, so reopening the popup
/// on the same page must not pay for the extraction again.
const PROBE_CACHE_TTL = 10 * 60 * 1000;
const PROBE_CACHE_LIMIT = 40;
const probeKey = (url: string) => `probe:${normalizeTikTokUrl(url) ?? url}`;

async function rememberedProbe(url: string): Promise<ProbeResult | null> {
  try {
    const key = probeKey(url);
    const stored = await browser.storage.local.get(key);
    const entry = stored?.[key] as { at?: number; value?: ProbeResult } | undefined;
    if (entry?.value && typeof entry.at === 'number' && Date.now() - entry.at < PROBE_CACHE_TTL) {
      return entry.value;
    }
    if (entry) await browser.storage.local.remove(key);
  } catch {
    // A cache miss is always safe; the popup probes again.
  }
  return null;
}

async function rememberProbe(url: string, value: ProbeResult) {
  try {
    await browser.storage.local.set({ [probeKey(url)]: { at: Date.now(), value } });
    const all = await browser.storage.local.get(null);
    const keys = Object.keys(all).filter((name) => name.startsWith('probe:'));
    const entries = keys
      .map((name) => ({ name, at: (all[name] as { at?: number } | undefined)?.at ?? 0 }))
      .sort((left, right) => right.at - left.at);
    const stale = entries
      .filter((entry) => Date.now() - entry.at >= PROBE_CACHE_TTL)
      .concat(entries.slice(PROBE_CACHE_LIMIT))
      .map((entry) => entry.name);
    if (stale.length > 0) await browser.storage.local.remove([...new Set(stale)]);
  } catch {
    // The cache is an optimisation; never fail a probe over storage.
  }
}

async function bg<T>(method: string, params?: Record<string, unknown>): Promise<T> {
  const response = (await browser.runtime.sendMessage({
    scope: 'zylra',
    kind: 'request',
    method,
    params,
  })) as BackgroundResponse<T> | undefined;
  if (!response) throw new Error('background unavailable');
  if (!response.ok) {
    const error = new Error(response.error) as Error & { code?: string };
    error.code = response.code;
    throw error;
  }
  return response.data;
}

function toast(message: string) {
  dom.toast.textContent = message;
  dom.toast.classList.add('show');
  if (toastTimer) clearTimeout(toastTimer);
  toastTimer = setTimeout(() => dom.toast.classList.remove('show'), 3200);
}

function setBusy(busy: boolean) {
  dom.statusDot.classList.toggle('busy', busy);
}

function setOnline(online: boolean) {
  dom.statusDot.classList.toggle('online', online);
  dom.statusPill.classList.toggle('online', online);
  const label = online ? t('online') : t('offline');
  dom.statusDot.title = label;
  dom.statusPill.title = label;
  dom.statusLabel.textContent = label;
}

function showNotice(options: {
  title: string;
  body: string;
  command?: string;
  retry?: boolean;
  more?: string;
  moreHref?: string;
  kind?: NoticeKind;
}) {
  noticeKind = options.kind ?? null;
  dom.notice.classList.remove('hidden');
  dom.noticeTitle.textContent = options.title;
  dom.noticeBody.textContent = options.body;
  if (options.command) {
    dom.noticeCommand.classList.remove('hidden');
    dom.noticeCode.textContent = options.command;
  } else {
    dom.noticeCommand.classList.add('hidden');
  }
  dom.retry.classList.toggle('hidden', !options.retry);
  dom.retry.textContent = t('retry');
  dom.more.classList.toggle('hidden', !options.more);
  if (options.more) dom.more.textContent = options.more;
  dom.target.classList.add('hidden');
  dom.skeleton.classList.add('hidden');
}

function hideNotice() {
  noticeKind = null;
  dom.notice.classList.add('hidden');
}

function stopStartingPoll() {
  if (startPollTimer !== null) {
    clearInterval(startPollTimer);
    startPollTimer = null;
  }
}

function ensureStartingPoll() {
  if (startPollTimer !== null) return;
  startPollSince = Date.now();
  startPollTimer = window.setInterval(() => {
    if (Date.now() - startPollSince > 15000) {
      stopStartingPoll();
      showNotice({
        title: t('appUnavailableTitle'),
        body: t('appUnavailableBody'),
        retry: true,
        more: t('openOptions'),
        kind: 'appUnavailable',
      });
      return;
    }
    // Ask the background to re-send hello on the live port (D2).
    void refreshStatus();
  }, 500);
}

function applyStatus(status: StatusPayload) {
  if (status.hostMissing) {
    stopStartingPoll();
    setOnline(false);
    showNotice({
      title: t('hostMissingTitle'),
      body: t('hostMissingBody'),
      retry: true,
      more: t('openOptions'),
      kind: 'hostMissing',
    });
    return;
  }
  if (status.hostForbidden) {
    stopStartingPoll();
    setOnline(false);
    showNotice({
      title: t('hostForbiddenTitle'),
      body: t('hostForbiddenBody'),
      retry: true,
      more: t('openOptions'),
      kind: 'hostForbidden',
    });
    return;
  }
  if (status.appRunning) {
    stopStartingPoll();
    setOnline(true);
    if (noticeKind === 'starting' || noticeKind === 'appUnavailable') hideNotice();
    if (!probeResult && !probing && pageUrl && isHttp(pageUrl)) void analyze(pageUrl);
    return;
  }
  if (status.appStarting) {
    setOnline(false);
    showNotice({
      title: t('starting'),
      body: t('startingBody'),
      kind: 'starting',
    });
    ensureStartingPoll();
    return;
  }
  stopStartingPoll();
  setOnline(false);
  if (status.hostFailure === 'unknown' || /bridge did not answer/i.test(status.lastError)) {
    showNotice({
      title: t('bridgeNotAnsweringTitle'),
      body: t('bridgeNotAnsweringBody'),
      retry: true,
      more: t('openOptions'),
      kind: 'bridgeNotAnswering',
    });
  } else if (status.hostPresent || status.connected) {
    showNotice({
      title: t('appUnavailableTitle'),
      body: t('appUnavailableBody'),
      retry: true,
      kind: 'appUnavailable',
    });
  }
}

async function refreshStatus() {
  try {
    const status = await bg<StatusPayload>('status');
    applyStatus(status);
  } catch {
    // The notice already reflects the failure state.
  }
}

function syncJobsPolling() {
  // Imp 7: no 2 s timer while the queue is empty or the popup is hidden.
  // renderJobs and onEvent call this again, so the next job event restarts it.
  const needsPolling = !document.hidden && jobs.size > 0;
  if (!needsPolling) {
    if (jobsPollTimer !== null) {
      clearInterval(jobsPollTimer);
      jobsPollTimer = null;
    }
    return;
  }
  if (jobsPollTimer === null) {
    jobsPollTimer = window.setInterval(() => {
      if (!document.hidden && jobs.size > 0) void refreshJobs();
      else syncJobsPolling();
    }, 2000);
  }
}

function showErrorNotice(error: unknown): boolean {
  const code = (error as { code?: string }).code;
  if (code === 'HOST_MISSING') {
    stopStartingPoll();
    setOnline(false);
    showNotice({
      title: t('hostMissingTitle'),
      body: t('hostMissingBody'),
      retry: true,
      more: t('openOptions'),
      kind: 'hostMissing',
    });
    return true;
  }
  if (code === 'HOST_FORBIDDEN') {
    stopStartingPoll();
    setOnline(false);
    showNotice({
      title: t('hostForbiddenTitle'),
      body: t('hostForbiddenBody'),
      retry: true,
      more: t('openOptions'),
      kind: 'hostForbidden',
    });
    return true;
  }
  if (code === 'BRIDGE_UNKNOWN') {
    stopStartingPoll();
    setOnline(false);
    showNotice({
      title: t('bridgeNotAnsweringTitle'),
      body: t('bridgeNotAnsweringBody'),
      retry: true,
      more: t('openOptions'),
      kind: 'bridgeNotAnswering',
    });
    return true;
  }
  if (code === 'APP_UNAVAILABLE') {
    stopStartingPoll();
    setOnline(false);
    showNotice({
      title: t('appUnavailableTitle'),
      body: t('appUnavailableBody'),
      retry: true,
      kind: 'appUnavailable',
    });
    return true;
  }
  return false;
}

function applyStaticText() {
  document.title = t('appName');
  dom.jobsHeading.textContent = t('jobs');
  dom.jobsEmpty.textContent = t('noJobs');
  dom.recentHeading.textContent = t('recent');
  dom.settings.title = t('settings');
  dom.openApp.title = t('openApp');
  dom.language.title = t('language');
  dom.language.setAttribute('aria-label', t('language'));
  dom.retry.textContent = t('retry');
  dom.download.textContent = t('download');
  dom.download.title = t('download');
  dom.qualityLabel.textContent = t('quality');
  dom.audioLabel.textContent = t('audioTrack');
  dom.audio.title = t('audioTrack');
  dom.quality.title = t('quality');
  dom.foot.textContent = `${t('appName')} · ${browser.runtime.getManifest().version}`;
  for (const input of dom.playlistField.querySelectorAll<HTMLInputElement>('input[name="playlist"]')) {
    const span = input.nextElementSibling as HTMLElement | null;
    if (span) span.textContent = input.value === 'all' ? t('wholePlaylist') : t('thisVideo');
  }
  const label = dom.playlistField.querySelector('.label');
  if (label) label.textContent = t('playlist');
}

function applyCaptureState(enabled: boolean, paused: boolean) {
  const state = !enabled ? 'off' : paused ? 'paused' : 'on';
  const label = !enabled
    ? t('captureToggleOff')
    : paused
      ? t('captureTogglePaused')
      : t('captureToggleOn');
  dom.capture.dataset.state = state;
  dom.capture.title = label;
  dom.capture.setAttribute('aria-label', label);
}

async function refreshCaptureState() {
  try {
    const settings = await getSettings();
    applyCaptureState(settings.captureEnabled, settings.capturePaused);
  } catch {
    // Storage is optional; keep the previous button state.
  }
}

function formatLabel(format: ProbeFormat): string {
  const parts = [format.label];
  const size = humanBytes(format.filesizeBytes ?? 0);
  if (size) parts.push(size);
  return parts.join(' · ');
}

const VIDEO_PRESETS = PRESET_OPTIONS.filter(
  (preset) => preset.value !== 'audio_mp3' && preset.value !== 'audio_flac',
);
const AUDIO_PRESETS = PRESET_OPTIONS.filter(
  (preset) => preset.value === 'audio_mp3' || preset.value === 'audio_flac',
);

function fillQuality(formats: ProbeFormat[]) {
  dom.quality.innerHTML = '';
  const auto = document.createElement('option');
  auto.value = 'auto';
  auto.textContent = t('presetAuto');
  dom.quality.append(auto);

  const presets = document.createElement('optgroup');
  presets.label = t('quality');
  for (const preset of VIDEO_PRESETS) {
    const option = document.createElement('option');
    option.value = preset.value;
    option.textContent = t(preset.labelKey);
    presets.append(option);
  }
  dom.quality.append(presets);

  // Popup's explicit choices are adaptive video streams. The backend pairs
  // each one with the best/selected audio, so the result is never silent.
  const videos = formats.filter((format) => format.kind === 'video');
  if (videos.length > 0) {
    const group = document.createElement('optgroup');
    group.label = t('selectQuality');
    for (const format of videos) {
      const option = document.createElement('option');
      option.value = format.formatId;
      option.textContent = formatLabel(format);
      group.append(option);
    }
    dom.quality.append(group);
  }

  const audioGroup = document.createElement('optgroup');
  audioGroup.label = t('audioOnly');
  for (const preset of AUDIO_PRESETS) {
    const option = document.createElement('option');
    option.value = preset.value;
    option.textContent = t(preset.labelKey);
    audioGroup.append(option);
  }
  dom.quality.append(audioGroup);
}

function fillAudio(formats: ProbeFormat[]) {
  dom.audio.innerHTML = '';
  const auto = document.createElement('option');
  auto.value = 'auto';
  auto.textContent = t('audioAuto');
  dom.audio.append(auto);

  const audios = formats.filter((format) => format.kind === 'audio');
  if (audios.length > 0) {
    const group = document.createElement('optgroup');
    group.label = t('audioTrack');
    for (const format of audios) {
      const option = document.createElement('option');
      option.value = format.formatId;
      option.textContent = formatLabel(format);
      group.append(option);
    }
    dom.audio.append(group);
  }
}

function showTarget(probe: ProbeResult) {
  probeResult = probe;
  hideNotice();
  dom.skeleton.classList.add('hidden');
  dom.target.classList.remove('hidden');
  dom.title.textContent = probe.title || probe.url;
  dom.title.title = probe.title || probe.url;
  dom.title.dir = 'auto';
  const bits: string[] = [];
  if (probe.extractor) bits.push(probe.extractor);
  if (probe.duration) bits.push(`${t('duration')} ${humanDuration(probe.duration)}`);
  if (pageIsPlaylist) bits.push(t('playlist'));
  dom.subtitle.textContent = bits.join(' · ');

  if (probe.thumbnail) {
    dom.thumb.src = probe.thumbnail;
    dom.thumb.classList.remove('hidden');
    dom.thumb.referrerPolicy = 'no-referrer';
  } else {
    dom.thumb.classList.add('hidden');
  }

  dom.playlistField.classList.toggle('hidden', !pageIsPlaylist);
  // Keep whatever the user already chose while the probe was running, as long
  // as that option is still offered; otherwise fall back to automatic.
  const previousQuality = dom.quality.value;
  const previousAudio = dom.audio.value;
  fillQuality(probe.formats);
  fillAudio(probe.formats);
  if ([...dom.quality.options].some((option) => option.value === previousQuality)) {
    dom.quality.value = previousQuality;
  }
  if ([...dom.audio.options].some((option) => option.value === previousAudio)) {
    dom.audio.value = previousAudio;
  }
  dom.hint.classList.remove('warn');
  dom.hint.textContent = t('analyzingHint');
}

function showPendingTitle(title: string) {
  hideNotice();
  dom.skeleton.classList.add('hidden');
  dom.target.classList.remove('hidden');
  dom.title.textContent = title;
  dom.title.title = title;
  dom.subtitle.textContent = t('analyzing');
  dom.thumb.classList.add('hidden');
  dom.playlistField.classList.toggle('hidden', !pageIsPlaylist);
  // Keep "Auto" and the presets selectable while the formats load, so an early
  // click uses the saved default preset instead of an empty value.
  fillQuality([]);
  fillAudio([]);
  dom.hint.classList.remove('warn');
  dom.hint.textContent = t('probingFormats');
}

function showSkeleton() {
  hideNotice();
  dom.target.classList.add('hidden');
  dom.skeleton.classList.remove('hidden');
}

function statusText(job: Job): string {
  if (job.state === 'downloading') {
    return [job.speed, job.eta].filter(Boolean).join(' · ');
  }
  if (job.state === 'completed') return t('completed');
  if (job.state === 'error') return errorText(job.errorCode, job.error, 90);
  if (job.state === 'paused') return t('paused');
  if (job.state === 'queued') return t('queued');
  if (job.state === 'expanding') return t('extracting');
  return job.state;
}

function renderJobs() {
  renderQueued = false;
  const list = [...jobs.values()].sort((a, b) => b.createdAt - a.createdAt);
  dom.jobs.replaceChildren();
  dom.jobsCount.textContent = list.length ? String(list.length) : '';
  dom.jobsEmpty.classList.toggle('hidden', list.length > 0);

  for (const job of list) {
    const item = document.createElement('li');
    item.className = `job ${job.state === 'error' ? 'error' : job.state === 'completed' ? 'done' : ''}`;

    const top = document.createElement('div');
    top.className = 'job-top';
    const title = document.createElement('span');
    title.className = 'job-title';
    title.textContent = job.title || job.url;
    title.title = job.title || job.url;
    title.dir = 'auto';
    const pct = document.createElement('span');
    pct.className = 'job-pct';
    if (job.state === 'error') {
      pct.textContent = t('failed');
    } else {
      pct.textContent = `${Math.floor(job.percent)}%`;
    }
    top.append(title, pct);

    const track = document.createElement('div');
    track.className = 'bar-track';
    const fill = document.createElement('div');
    fill.className = 'bar-fill';
    fill.style.width = `${Math.min(100, Math.max(0, job.percent))}%`;
    track.append(fill);

    const foot = document.createElement('div');
    foot.className = 'job-foot';
    const status = document.createElement('span');
    if (job.state === 'downloading') {
      status.textContent = statusText(job);
      status.dir = 'ltr';
    } else if (job.state === 'error') {
      status.textContent = errorText(job.errorCode, job.error, 160);
      status.dir = 'auto';
    } else {
      status.textContent = statusText(job);
    }
    const actions = document.createElement('div');
    actions.className = 'job-actions';

    if (job.state === 'downloading' || job.state === 'queued' || job.state === 'expanding') {
      const cancel = document.createElement('button');
      cancel.className = 'mini danger';
      cancel.type = 'button';
      cancel.textContent = t('cancel');
      cancel.addEventListener('click', async () => {
        cancel.disabled = true;
        try {
          await bg('cancel', { jobId: job.jobId });
          jobs.delete(job.jobId);
          queueRender();
        } catch (error) {
          toast(error instanceof Error ? error.message : String(error));
        }
      });
      actions.append(cancel);
    }

    if (job.state === 'completed') {
      const reveal = document.createElement('button');
      reveal.className = 'mini';
      reveal.type = 'button';
      reveal.textContent = t('reveal');
      reveal.addEventListener('click', async () => {
        try {
          await bg('reveal', { jobId: job.jobId });
        } catch (error) {
          toast(error instanceof Error ? error.message : String(error));
        }
      });
      actions.append(reveal);
    }

    foot.append(status, actions);
    item.append(top, track, foot);
    dom.jobs.append(item);
  }
  syncJobsPolling();
}

function queueRender() {
  if (renderQueued) return;
  renderQueued = true;
  requestAnimationFrame(renderJobs);
}

async function refreshJobs() {
  try {
    const list = await bg<Job[]>('listJobs');
    jobs = new Map(list.map((job) => [job.jobId, job]));
    queueRender();
    syncJobsPolling();
  } catch {
    // The notice already explains a missing host.
  }
}

async function renderRecent() {
  const stored = await browser.storage.local.get(RECENT_KEY);
  const recent = (stored?.[RECENT_KEY] as RecentItem[] | undefined) ?? [];
  dom.recent.replaceChildren();
  dom.recentSection.classList.toggle('hidden', recent.length === 0);
  for (const entry of recent.slice(0, 4)) {
    const item = document.createElement('li');
    const name = document.createElement('span');
    name.className = 'name';
    name.textContent = entry.title || entry.path;
    name.title = entry.path;
    name.dir = 'auto';
    const button = document.createElement('button');
    button.className = 'mini';
    button.type = 'button';
    button.textContent = t('reveal');
    button.addEventListener('click', async () => {
      try {
        await bg('reveal', { jobId: entry.jobId });
      } catch (error) {
        toast(error instanceof Error ? error.message : String(error));
      }
    });
    item.append(name, button);
    dom.recent.append(item);
  }
}

async function currentTab(): Promise<{ id: number | undefined; url: string; title: string }> {
  const [tab] = await browser.tabs.query({ active: true, currentWindow: true });
  return { id: tab?.id, url: tab?.url ?? '', title: (tab?.title ?? '').trim() };
}

function isHttp(url: string): boolean {
  return isDownloadableUrl(url);
}

/**
 * Best-effort playlist detection before anything is downloaded. The engine
 * re-checks the real playlist, this only decides whether to show the choice.
 */
function looksLikePlaylist(url: string): boolean {
  try {
    const parsed = new URL(url);
    if (parsed.searchParams.has('list')) return true;
    if (parsed.searchParams.get('listType') === 'playlist') return true;
    return /^\/(playlist|sets|album)(\/|$)/i.test(parsed.pathname);
  } catch {
    return false;
  }
}

async function analyze(url: string) {
  if (probing) return;
  probing = true;
  const cached = await rememberedProbe(url);
  if (cached) {
    probing = false;
    showTarget(cached);
    setOnline(true);
    if (!enqueueing) dom.download.disabled = false;
    return;
  }
  // The tab already knows its title. Showing it immediately means the popup
  // never looks stuck while yt-dlp resolves the formats behind it, and the
  // download button stays usable: one click sends the page with the current
  // choices, and the engine extracts what it needs anyway.
  showPendingTitle(pageTitle || url);
  if (!enqueueing) dom.download.disabled = false;
  setBusy(true);
  try {
    const result = await bg<ProbeResult>('probe', { url });
    showTarget(result);
    setOnline(true);
    void rememberProbe(url, result);
  } catch (error) {
    if (showErrorNotice(error)) {
      // Connection state notice replaces the target for now.
    } else {
      // The host answered but the page did not parse. Losing the cover image or
      // the format list must not block the download, so keep the target and
      // the primary button usable, with one short inline warning instead of a
      // notice that hides the download action.
      showTarget({
        url,
        engine: 'ytdlp',
        title: pageTitle,
        extractor: '',
        thumbnail: '',
        duration: '',
        formats: [],
      });
      dom.hint.classList.add('warn');
      dom.hint.textContent = `${t('probeDegradedTitle')} ${t('probeDegradedBody')}`;
      setOnline(true);
    }
  } finally {
    probing = false;
    setBusy(false);
    // An enqueue started while the probe was running owns the button state.
    if (!enqueueing) dom.download.disabled = false;
  }
}

function currentPlaylist(): 'item' | 'all' {
  const checked = dom.playlistField.querySelector<HTMLInputElement>('input[name="playlist"]:checked');
  return checked?.value === 'all' ? 'all' : 'item';
}

async function download() {
  if (!pageUrl || enqueueing) return;
  enqueueing = true;
  dom.download.disabled = true;
  try {
    const settings = await getSettings();
    const choice = resolveChoice(dom.quality.value, dom.audio.value, settings.defaultPreset);
    const payload: Record<string, unknown> = {
      url: pageUrl,
      pageUrl,
      preset: choice.preset,
      playlist: pageIsPlaylist ? currentPlaylist() : settings.defaultPlaylist,
      title: probeResult?.title || pageTitle,
    };
    if (choice.formatId) payload.formatId = choice.formatId;
    if (choice.audioFormatId) payload.audioFormatId = choice.audioFormatId;
    const result = await bg<{ jobId: number; duplicate?: boolean }>('enqueue', payload);
    toast(result.duplicate ? t('duplicate') : t('started'));
    await refreshJobs();
  } catch (error) {
    if (!showErrorNotice(error)) {
      toast(shortError(error instanceof Error ? error.message : String(error)));
    }
  } finally {
    enqueueing = false;
    dom.download.disabled = false;
  }
}

function onEvent(event: Envelope) {
  if (event.type === 'jobUpdate' || event.type === 'jobDone' || event.type === 'jobError') {
    const payload = event.payload as Job | JobDoneEvent | JobErrorEvent;
    const jobId = (payload as Job).jobId;
    if (typeof jobId !== 'number') return;
    const existing = jobs.get(jobId);
    if (event.type === 'jobUpdate') {
      const next = { ...(existing ?? ({} as Job)), ...(payload as Job) };
      if (next.state !== 'error') next.errorCode = '';
      jobs.set(jobId, next);
    } else if (event.type === 'jobDone') {
      if (existing) {
        existing.state = 'completed';
        existing.percent = 100;
        existing.filename = (payload as JobDoneEvent).path;
      }
      void renderRecent();
    } else {
      if (existing) {
        existing.state = 'error';
        existing.error = (payload as JobErrorEvent).message;
        existing.errorCode = (payload as JobErrorEvent).code;
      }
    }
    queueRender();
  } else if (event.type === 'status') {
    applyStatus(event.payload as StatusPayload);
  } else if (
    event.type === 'hostMissing' ||
    event.type === 'hostForbidden' ||
    event.type === 'disconnected' ||
    event.type === 'appClosed'
  ) {
    setOnline(false);
    stopStartingPoll();
  }
}

async function init() {
  await initI18n();
  applyDirection();
  applyStaticText();
  dom.download.textContent = t('download');

  const settings = await getSettings();
  appliedLanguage = settings.language;
  fillLanguageOptions(dom.language, settings.language);
  const playlistInput = dom.playlistField.querySelector<HTMLInputElement>(
    `input[name="playlist"][value="${settings.defaultPlaylist}"]`,
  );
  if (playlistInput) playlistInput.checked = true;

  void refreshCaptureState();
  browser.storage.onChanged.addListener((changes, area) => {
    if (area !== 'local' || !changes.settings) return;
    const next = changes.settings.newValue as Partial<Settings> | undefined;
    // A language chosen in another extension page lands here too; reload so
    // every label and the text direction switch together.
    if (next?.language !== undefined && next.language !== appliedLanguage) {
      window.location.reload();
      return;
    }
    void refreshCaptureState();
  });
  dom.language.addEventListener('change', async () => {
    const chosen = dom.language.value;
    const next = isExtensionLanguage(chosen) ? chosen : 'auto';
    appliedLanguage = next;
    try {
      await saveSettings({ language: next });
    } catch {
      // The reload below still applies the saved language from storage.
    }
    window.location.reload();
  });
  window.addEventListener('online', () => void refreshCaptureState());

  dom.capture.addEventListener('click', async () => {
    const settings = await getSettings();
    if (!settings.captureEnabled) {
      void browser.runtime.openOptionsPage();
      return;
    }
    const nextPaused = !settings.capturePaused;
    applyCaptureState(true, nextPaused);
    try {
      await saveSettings({ capturePaused: nextPaused });
    } catch {
      void refreshCaptureState();
    }
  });
  dom.settings.addEventListener('click', () => {
    void browser.runtime.openOptionsPage();
  });
  dom.openApp.addEventListener('click', async () => {
    try {
      await bg('openApp');
      setOnline(true);
      toast(t('openApp'));
    } catch (error) {
      toast(shortError(error instanceof Error ? error.message : String(error)));
    }
  });
  dom.retry.addEventListener('click', () => {
    void refreshStatus();
    if (pageUrl) void analyze(pageUrl);
  });
  dom.more.addEventListener('click', () => {
    void browser.runtime.openOptionsPage();
  });
  dom.download.addEventListener('click', () => void download());

  browser.runtime.onMessage.addListener((message) => {
    const data = message as BackgroundEvent | undefined;
    if (data?.scope === 'zylra' && data.kind === 'event') onEvent(data.event);
  });

  // Instant paint from the last status saved in session storage (D11), then
  // ask the background for the live status; the worker connects lazily.
  try {
    const cached = await bg<StatusPayload>('cachedStatus');
    if (cached) applyStatus(cached);
  } catch {
    // No cached status yet.
  }
  void refreshStatus();

  document.addEventListener('visibilitychange', syncJobsPolling);
  window.addEventListener('pagehide', () => {
    stopStartingPoll();
    if (jobsPollTimer !== null) {
      clearInterval(jobsPollTimer);
      jobsPollTimer = null;
    }
  });

  const tab = await currentTab();
  pageUrl = tab.url;
  pageTitle = tab.title;
  if (isHttp(pageUrl)) {
    const resolved = await resolveTikTokTabUrl(tab.id, pageUrl);
    if (resolved) pageUrl = resolved;
  }
  pageIsPlaylist = isHttp(pageUrl) && looksLikePlaylist(pageUrl);
  if (!isHttp(pageUrl)) {
    showNotice({
      title: t('invalidUrl'),
      body: t('unsupported'),
    });
    setOnline(false);
    await refreshJobs();
    await renderRecent();
    return;
  }

  void renderRecent();
  // Never let metadata resolution hold the queue behind it.
  void analyze(pageUrl);
  await refreshJobs();
  syncJobsPolling();
}

void init();
