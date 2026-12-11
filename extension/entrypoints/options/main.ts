import { browser } from 'wxt/browser';
import { applyDirection, initI18n, t } from '../../lib/i18n';
import { PRESET_OPTIONS, getSettings, saveSettings, type Preset } from '../../lib/settings';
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
  byId('save').textContent = t('save');
  byId('open-app').textContent = t('openApp');
  byId('refresh').textContent = t('retry');
  byId('install-help').textContent = `${t('hostMissingBody')} ${t('installHint')}`;
  byId('foot').textContent = `${t('appName')} ${browser.runtime.getManifest().version}`;
  language.options[0]!.textContent = t('langAuto');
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

async function load() {
  const settings = await getSettings();
  await initI18n();
  applyDirection();
  applyText();
  fillPresets();
  presetSelect.value = settings.defaultPreset;
  playlistSelect.value = settings.defaultPlaylist;
  notify.checked = settings.notifyOnComplete;
  language.value = settings.language;
  void refreshStatus();
}

async function refreshStatus() {
  const host = byId('diag-host');
  const app = byId('diag-app');
  const protocol = byId('diag-protocol');
  const error = byId('diag-error');
  host.textContent = '—';
  app.textContent = '—';
  protocol.textContent = '—';
  error.textContent = '—';
  try {
    const status = await bg<StatusPayload>('status');
    host.textContent = status.hostVersion || (status.hostMissing ? 'not installed' : '—');
    app.textContent = status.appVersion || (status.connected ? '' : 'not running');
    protocol.textContent = status.protocol ? `${status.protocol.min} – ${status.protocol.max}` : '—';
    error.textContent = status.lastError || '—';
  } catch (reason) {
    error.textContent = reason instanceof Error ? reason.message : String(reason);
  }
}

presetSelect.addEventListener('change', () => void save());
playlistSelect.addEventListener('change', () => void save());
notify.addEventListener('change', () => void save());
language.addEventListener('change', () => void save());

async function save() {
  await saveSettings({
    defaultPreset: presetSelect.value as Preset,
    defaultPlaylist: playlistSelect.value === 'all' ? 'all' : 'item',
    notifyOnComplete: notify.checked,
    language: language.value as 'auto' | 'en' | 'ar',
  });
  await initI18n();
  applyDirection();
  applyText();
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
byId('refresh').addEventListener('click', () => void refreshStatus());
byId('open-app').addEventListener('click', async () => {
  try {
    await bg('openApp');
    await refreshStatus();
  } catch (reason) {
    byId('diag-error').textContent = reason instanceof Error ? reason.message : String(reason);
  }
});

void load();
