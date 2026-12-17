import { defineConfig } from "vite";
import react from "@vitejs/plugin-react";

export default defineConfig({
  // GitHub Pages serves the site under /zylra/; a custom domain such as
  // zylra.aetherdz.cv serves it at the root. SITE_BASE lets the build decide.
  base: process.env.SITE_BASE ?? "/zylra/",
  plugins: [react()],
  build: {
    outDir: "../docs",
    // docs/ also holds tracked files (perf evidence, extension notes) that
    // scripts/build-site.mjs preserves while removing stale generated assets.
    emptyOutDir: false,
  },
});
