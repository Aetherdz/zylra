import { defineConfig } from 'wxt';
import type { Browser } from 'wxt/browser';
import { readFileSync } from 'node:fs';
import { resolve } from 'node:path';

// Pins the unpacked/dev extension ID so the native host manifest can allow it.
// The private key stays out of git (see keys/.gitignore); the public key here is
// safe to publish and only fixes the origin for this build.
const pinned = JSON.parse(
  readFileSync(resolve(process.cwd(), 'keys/extension-id.json'), 'utf8'),
) as { key: string; id: string };

export default defineConfig({
  manifestVersion: 3,
  srcDir: '.',
  outDir: '.output',
  modules: [],
  // Keep the signing key and its private material out of the published
  // sources zip; only the manifest key (keys/extension-id.json) is public.
  zip: {
    excludeSources: ['keys/**'],
  },
  manifest: ({ browser }) => ({
    name: '__MSG_appName__',
    description: '__MSG_appDesc__',
    default_locale: 'en',
    // Chromium derives the extension ID from this key. Firefox ignores it and
    // uses browser_specific_settings.gecko.id instead.
    ...(browser === 'firefox' ? {} : { key: pinned.key }),
    permissions: [
      'nativeMessaging',
      'contextMenus',
      'activeTab',
      'scripting',
      'storage',
      'notifications',
      'alarms',
    ],
    // Capture permissions are optional and requested only when the user enables
    // browser capture. Firefox < 128 does not support optional_host_permissions,
    // so host match patterns live in optional_permissions there.
    ...(browser === 'firefox'
      ? {
          optional_permissions: [
            'downloads',
            'cookies',
            'http://*/*',
            'https://*/*',
          ] as Browser.runtime.ManifestOptionalPermission[],
        }
      : {
          optional_permissions: ['downloads', 'cookies'],
          optional_host_permissions: ['http://*/*', 'https://*/*'],
        }),
    action: {
      default_title: '__MSG_actionTitle__',
    },
    commands: {
      'analyze-page': {
        suggested_key: { default: 'Alt+Shift+Z' },
        description: '__MSG_commandAnalyze__',
      },
    },
    browser_specific_settings:
      browser === 'firefox'
        ? {
            gecko: {
              id: 'zylra@zylra.app',
              strict_min_version: '121.0',
              data_collection_permissions: { required: ['none'] },
            },
          }
        : undefined,
  }),
  vite: () => ({
    build: {
      target: 'chrome110',
    },
  }),
});
