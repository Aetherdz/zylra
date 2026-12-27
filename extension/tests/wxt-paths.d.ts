// Test-only completion of the generated WXT runtime typing: `wxt prepare`
// (postinstall) augments `browser.runtime` with `getURL`, which the standalone
// test compilation does not load from `.wxt/types/paths.d.ts`.
import 'wxt/browser';

declare module 'wxt/browser' {
  interface WxtRuntime {
    getURL(path: string): string;
  }
}
