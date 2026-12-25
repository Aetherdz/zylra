import { browser } from 'wxt/browser';
import { applyDirection, fillLanguageOptions, initI18n, t } from '../../lib/i18n';
import {
  PRESET_OPTIONS,
  getSettings,
  saveSettings,
  type ExtensionLanguage,
  type Preset,
  type Settings,
} from '../../lib/settings';
import { normalizeExclusions, normalizeMinSizeMb } from '../../lib/capture';
import type { BackgroundResponse, StatusPayload } from '../../lib/messages';

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`missing element: ${id}`);
  return node as T;
}

const presetSelect = byId<HTMLSelectElement>('default-preset');
const playlistSelect = byId<HTMLSelectElement>('default-playlist');
const notify = byId<HTMLInputElement>('notify');
const language = byId<HTMLSelectElement>('language');
const captureEnabled = byId<HTMLInputElement>('capture-enabled');
const capturePaused = byId<HTMLInputElement>('capture-paused');
const captureMinSize = byId<HTMLInputElement>('capture-min-size');
const captureExclusions = byId<HTMLTextAreaElement>('capture-exclusions');
const captureStatus = byId<HTMLElement>('capture-status');
const saved = byId<HTMLElement>('saved');

async function bg<T>(method: string, params?: Record<string, unknown>): Promise<T> {
  const response = (await browser.runtime.sendMessage({
    scope: 'zylra',
    kind: 'request',
    method,
    params,
  })) as BackgroundResponse<T> | undefined;
  if (!response) throw new Error('background unavailable');
  if (!response.ok) throw new Error(response.error);
  return response.data;
}

function applyText() {
  byId('page-title').textContent = t('appName');
  byId('page-lead').textContent = t('tagline');
  byId('defaults-title').textContent = t('settings');
  byId('label-preset').textContent = t('defaultPreset');
  byId('label-playlist').textContent = t('defaultPlaylist');
  byId('label-notify').textContent = t('notifyOnComplete');
  byId('label-language').textContent = t('language');
  byId('diag-title').textContent = t('diagnostics');
  byId('diag-host-label').textContent = t('hostVersion');
  byId('diag-app-label').textContent = t('appVersion');
  byId('diag-protocol-label').textContent = t('protocol');
  byId('diag-error-label').textContent = t('lastError');
  byId('capture-title').textContent = t('captureSection');
  byId('label-capture-enabled').textContent = t('captureEnabled');
  byId('capture-enabled-hint').textContent = t('captureEnabledHint');
  byId('label-capture-paused').textContent = t('capturePaused');
  byId('capture-paused-hint').textContent = t('capturePausedHint');
  byId('label-capture-min-size').textContent = t('captureMinSize');
  byId('capture-min-size-hint').textContent = t('captureMinSizeHint');
  byId('label-capture-exclusions').textContent = t('captureExclusions');
  byId('capture-exclusions-hint').textContent = t('captureExclusionsHint');
  captureExclusions.placeholder = t('captureExclusionsPlaceholder');
  byId('save').textContent = t('save');
  byId('open-app').textContent = t('openApp');
  byId('refresh').textContent = t('retry');
  byId('install-help').textContent = `${t('hostMissingBody')} ${t('installHint')}`;
  byId('foot').textContent = `${t('appName')} ${browser.runtime.getManifest().version}`;
  playlistSelect.options[0]!.textContent = t('thisVideo');
  playlistSelect.options[1]!.textContent = t('wholePlaylist');
}

function fillPresets() {
  presetSelect.replaceChildren();
  for (const option of PRESET_OPTIONS) {
    const node = document.createElement('option');
    node.value = option.value;
    node.textContent = t(option.labelKey);
    presetSelect.append(node);
  }
}

function syncCapturePausedState() {
  capturePaused.disabled = !captureEnabled.checked;
}

async function checkCapturePermissions() {
  if (!captureEnabled.checked) {
    captureStatus.textContent = '';
    return;
  }
  try {
    const granted = await browser.permissions.contains({
      permissions: ['downloads', 'cookies'],
      origins: ['http://*/*', 'https://*/*'],
    });
    captureStatus.textContent = granted ? '' : t('capturePermissionMissing');
  } catch {
    // Best effort: permission status is optional.
  }
}

async function load() {
  const settings = await getSettings();
  await initI18n();
  applyDirection();
  applyText();
  fillPresets();
  presetSelect.value = settings.defaultPreset;
  playlistSelect.value = settings.defaultPlaylist;
  notify.checked = settings.notifyOnComplete;
  fillLanguageOptions(language, settings.language);
  captureEnabled.checked = settings.captureEnabled;
  capturePaused.checked = settings.capturePaused;
  captureMinSize.value = String(settings.captureMinSizeMb);
  captureExclusions.value = settings.captureExclusions.join('\n');
  syncCapturePausedState();
  await checkCapturePermissions();
  try {
    const cached = await bg<StatusPayload>('cachedStatus');
    if (cached) applyStatus(cached);
  } catch {
    // No cached status yet.
  }
  void refreshStatus(false);
}

let startingTimer: number | null = null;
let startingSince = 0;
let checking = false;
let lastStatus: StatusPayload | null = null;

function stopStartingPoll() {
  if (startingTimer !== null) {
    clearInterval(startingTimer);
    startingTimer = null;
  }
}

function applyStatus(status: StatusPayload) {
  lastStatus = status;
  const host = byId('diag-host');
  const app = byId('diag-app');
  const protocol = byId('diag-protocol');
  const error = byId('diag-error');
  host.textContent = status.hostVersion || (status.hostMissing ? t('notInstalled') : '—');
  app.textContent = status.appRunning
    ? status.appVersion || '—'
    : status.appStarting
      ? t('starting')
      : status.connected || status.hostPresent
        ? t('notRunning')
        : '—';
  protocol.textContent = status.protocol ? `${status.protocol.min} – ${status.protocol.max}` : '—';
  error.textContent = status.lastError || '—';

  if (status.appRunning) {
    stopStartingPoll();
  } else if (status.appStarting) {
    // Re-send hello every 500 ms for at most 15 s while the app opens (D2).
    if (startingTimer === null) {
      startingSince = Date.now();
      startingTimer = window.setInterval(() => {
        if (Date.now() - startingSince > 15000) {
          stopStartingPoll();
          return;
        }
        void refreshStatus(false);
      }, 500);
    }
  } else {
    stopStartingPoll();
  }
}

async function refreshStatus(manual = false) {
  if (manual) {
    if (checking) return;
    checking = true;
    const button = byId<HTMLButtonElement>('refresh');
    button.disabled = true;
    button.textContent = t('checking');
  }
  try {
    const status = await bg<StatusPayload>('status');
    applyStatus(status);
  } catch (reason) {
    byId('diag-error').textContent = reason instanceof Error ? reason.message : String(reason);
  } finally {
    if (manual) {
      checking = false;
      const button = byId<HTMLButtonElement>('refresh');
      button.disabled = false;
      button.textContent = t('retry');
    }
  }
}

presetSelect.addEventListener('change', () => void save());
playlistSelect.addEventListener('change', () => void save());
notify.addEventListener('change', () => void save());
language.addEventListener('change', () => void save());
captureEnabled.addEventListener('change', syncCapturePausedState);

async function save() {
  // Call permissions.request synchronously at the start of the async handler so
  // the browser still considers this a user gesture.
  let enabled = captureEnabled.checked;
  if (enabled) {
    let granted = false;
    try {
      granted = await browser.permissions.request({
        permissions: ['downloads', 'cookies'],
        origins: ['http://*/*', 'https://*/*'],
      });
    } catch {
      granted = false;
    }
    if (!granted) {
      enabled = false;
      captureEnabled.checked = false;
      captureStatus.textContent = t('capturePermissionDenied');
    } else {
      captureStatus.textContent = '';
    }
  } else {
    captureStatus.textContent = '';
  }
  const next = await saveSettings({
    defaultPreset: presetSelect.value as Preset,
    defaultPlaylist: playlistSelect.value === 'all' ? 'all' : 'item',
    notifyOnComplete: notify.checked,
    language: language.value as 'auto' | ExtensionLanguage,
    captureEnabled: enabled,
    capturePaused: capturePaused.checked,
    captureMinSizeMb: normalizeMinSizeMb(
      captureMinSize.value.trim() === '' ? undefined : Number(captureMinSize.value),
    ),
    captureExclusions: normalizeExclusions(captureExclusions.value.split(/\r?\n/)),
  });
  await initI18n();
  applyDirection();
  applyText();
  // Re-render the preset labels in the new language and keep the saved choice.
  fillPresets();
  presetSelect.value = next.defaultPreset;
  playlistSelect.value = next.defaultPlaylist;
  fillLanguageOptions(language, next.language);
  captureEnabled.checked = next.captureEnabled;
  capturePaused.checked = next.capturePaused;
  captureMinSize.value = String(next.captureMinSizeMb);
  captureExclusions.value = next.captureExclusions.join('\n');
  syncCapturePausedState();
  if (lastStatus) applyStatus(lastStatus);
  saved.textContent = t('saved');
  saved.classList.add('show');
  setTimeout(() => saved.classList.remove('show'), 1600);
  try {
    await bg('settingsChanged');
  } catch {
    // The menu labels refresh on the next install/startup.
  }
}

byId('save').addEventListener('click', () => void save());
byId('refresh').addEventListener('click', () => void refreshStatus(true));
byId('open-app').addEventListener('click', async () => {
  try {
    await bg('openApp');
    await refreshStatus(false);
  } catch (reason) {
    byId('diag-error').textContent = reason instanceof Error ? reason.message : String(reason);
  }
});

/** Follows a language chosen in the popup or onboarding without discarding
    unsaved edits on this page. */
async function refreshLanguage() {
  await initI18n();
  applyDirection();
  applyText();
  const settings = await getSettings();
  fillLanguageOptions(language, settings.language);
  const chosenPreset = presetSelect.value;
  fillPresets();
  presetSelect.value = chosenPreset;
  if (lastStatus) applyStatus(lastStatus);
}

browser.storage.onChanged.addListener((changes, area) => {
  if (area !== 'local' || !changes.settings) return;
  const next = changes.settings.newValue as Partial<Settings> | undefined;
  if (next?.language === undefined || next.language === language.value) return;
  void refreshLanguage();
});

window.addEventListener('pagehide', stopStartingPoll);
void load();
