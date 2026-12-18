import { browser } from 'wxt/browser';
import { applyDirection, initI18n, t } from '../../lib/i18n';
import type { BackgroundResponse, StatusPayload } from '../../lib/messages';

function byId<T extends HTMLElement>(id: string): T {
  const node = document.getElementById(id);
  if (!node) throw new Error(`missing element: ${id}`);
  return node as T;
}

async function status(): Promise<StatusPayload> {
  const response = (await browser.runtime.sendMessage({
    scope: 'zylra',
    kind: 'request',
    method: 'status',
  })) as BackgroundResponse<StatusPayload> | undefined;
  if (!response?.ok) throw new Error(response?.error ?? 'background unavailable');
  return response.data;
}

async function retry() {
  const line = byId('status');
  line.classList.remove('bad');
  line.textContent = t('connecting');
  try {
    const result = await status();
    if (result.appRunning) {
      line.textContent = `${t('online')} · v${result.appVersion}`;
    } else if (result.appStarting) {
      line.textContent = t('starting');
    } else {
      line.classList.add('bad');
      line.textContent = result.lastError || t('offline');
    }
  } catch (reason) {
    line.classList.add('bad');
    line.textContent = reason instanceof Error ? reason.message : String(reason);
  }
}

function paint() {
  byId('page-title').textContent = t('onboardingTitle');
  byId('page-lead').textContent = t('onboardingLead');
  byId('step1').textContent = t('onboardingStep1');
  byId('step2').textContent = t('onboardingStep2');
  byId('step3').textContent = t('onboardingStep3');
  byId('retry').textContent = t('retry');
  byId('options').textContent = t('openOptions');
  byId('download').textContent = t('downloadApp');
  byId('foot').textContent = t('onboardingFoot');
}

async function init() {
  await initI18n();
  applyDirection();
  paint();
  byId('retry').addEventListener('click', () => void retry());
  byId('options').addEventListener('click', () => {
    void browser.runtime.openOptionsPage();
  });
  await retry();
}

void init();
