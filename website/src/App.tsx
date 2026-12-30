import { type CSSProperties, useEffect, useMemo, useRef, useState } from "react";
import { BrandMark, ZylraGlyph } from "./BrandMark";
import { FooterWaves, HeroWaves } from "./Backdrop";
import { HeroTiltWindow, SpotlightCard, TiltedPreview } from "./Motion";
import { PerfSection } from "./Perf";
import HelpPage from "./HelpPage";
import { applyDocumentSeo } from "./seo";
import { ArrowGlyph, DownloadGlyph, Glyph, ShellCommand, type GlyphName } from "./ui";
import {
  COMPARE,
  HELP_COPY,
  LANGUAGES,
  LANGUAGE_HTML,
  LANGUAGE_NATIVE,
  LANGUAGE_SHORT,
  TICKER,
  copy,
  directionFor,
  langFromPath,
  pageFromPath,
  pagePath,
  parseLang,
  pathWithLang,
  type Copy,
  type Lang,
  type Page,
} from "./i18n";
type Theme = "light" | "dark";
type ThemePref = Theme | "system";
interface ReleaseAsset {
  name: string;
  browser_download_url: string;
}

interface Release {
  tag_name: string;
  html_url: string;
  assets: ReleaseAsset[];
}

const INSTALL_COMMANDS = {
  linux: "curl -fsSL https://zylra.aether-dz.cv/extension/install-linux.sh | bash",
  windows: "irm https://zylra.aether-dz.cv/extension/install-windows.ps1 | iex",
  macos: "curl -fsSL https://zylra.aether-dz.cv/extension/install-macos.sh | bash",
} as const;

const APP_INSTALL_COMMANDS = {
  unix: "curl -fsSL https://zylra.aether-dz.cv/install.sh | bash",
  windows: "irm https://zylra.aether-dz.cv/install.ps1 | iex",
} as const;

const CLI_INSTALL_COMMANDS = {
  unix: "curl -fsSL https://zylra.aether-dz.cv/cli/install.sh | bash",
  windows: "irm https://zylra.aether-dz.cv/cli/install.ps1 | iex",
} as const;

const CLI_DOCS = "https://github.com/Aetherdz/zylra/blob/main/docs/cli.md";

const CLI_EXAMPLES: Array<{ command: string; hint: keyof Copy }> = [
  { command: "zylra-cli add https://example.com/file.zip", hint: "cliEx1Hint" },
  { command: "zylra-cli list", hint: "cliEx2Hint" },
  { command: "zylra-cli --json list", hint: "cliEx3Hint" },
  {
    command: "zylra-cli --launch add https://example.com/file.zip",
    hint: "cliEx4Hint",
  },
  { command: "zylra-cli status 12", hint: "cliEx5Hint" },
];

const BASE = import.meta.env.BASE_URL;
// The live demo is built by `npm run build:site` into <site>/app/. A host that
// only builds this package (the Vercel project) has no copy, so it falls back
// to the GitHub Pages build instead of embedding a 404.
const DEMO =
  import.meta.env.VITE_DEMO_URL ??
  (BASE === "/" ? "https://aetherdz.github.io/zylra/app/" : `${BASE}app/`);

const REPO = "Aetherdz/zylra";
const REPO_URL = `https://github.com/${REPO}`;
const RELEASES = `https://github.com/${REPO}/releases/latest`;
const API = `https://api.github.com/repos/${REPO}/releases/latest`;
const REPO_API = `https://api.github.com/repos/${REPO}`;
const STATS_KEY = "zylra-repo-stats";
const STATS_TTL = 30 * 60 * 1000;

const CHROMIUM_PATHS = [
  "chrome://extensions",
  "edge://extensions",
  "brave://extensions",
  "opera://extensions",
  "vivaldi://extensions",
] as const;

const FIREFOX_PATH = "about:debugging#/runtime/this-firefox";

/* The top navigation. Every entry is its own page; the home page carries the
   hero, the how-it-works cards and the browser comparison. */
const NAV: Array<{ page: Page; key: keyof Copy }> = [
  { page: "features", key: "navApp" },
  { page: "extension", key: "navExtension" },
  { page: "cli", key: "navCli" },
  { page: "faq", key: "navQuestions" },
];

/* Real captures of the desktop app and the extension popup, mirrored for the
   dark and light planes so the previews match the active theme. */
const SURFACE_PREVIEWS = [
  {
    src: "screenshots/preview-queue.webp",
    srcLight: "screenshots/preview-queue-light.webp",
    width: 2000,
    height: 1250,
    popup: false,
  },
  {
    src: "screenshots/preview-popup.webp",
    srcLight: "screenshots/preview-popup-light.webp",
    width: 768,
    height: 1160,
    popup: true,
  },
  {
    src: "screenshots/preview-history.webp",
    srcLight: "screenshots/preview-history-light.webp",
    width: 2000,
    height: 1250,
    popup: false,
  },
] as const;

function detectPlatform(): "linux" | "windows" | "macos" | "unknown" {
  if (typeof navigator === "undefined") return "unknown";
  const value = navigator.userAgent.toLowerCase();
  if (value.includes("win")) return "windows";
  if (value.includes("mac")) return "macos";
  if (value.includes("linux") || value.includes("x11")) return "linux";
  return "unknown";
}

function pickAsset(
  release: Release | null,
  platform: "linux" | "windows" | "macos" | "unknown",
): { name: string; url: string } | null {
  if (!release) return null;
  const assets = release.assets.filter(
    (asset) => !/sha256|sig|latest\.json/i.test(asset.name),
  );
  const order: RegExp[] =
    platform === "windows"
      ? [/\.exe$/i, /\.msi$/i]
      : platform === "macos"
        ? [/\.dmg$/i, /\.app\.tar\.gz$/i]
        : platform === "linux"
          ? [/\.appimage$/i, /\.deb$/i, /\.rpm$/i]
          : [/\.appimage$/i, /\.exe$/i, /\.dmg$/i];
  for (const pattern of order) {
    const found = assets.find((asset) => pattern.test(asset.name));
    if (found) return { name: found.name, url: found.browser_download_url };
  }
  return null;
}

type PlatformAssetKind = "windows" | "macos" | "appimage" | "deb";

const ASSET_FORMAT: Record<PlatformAssetKind, string> = {
  windows: ".exe",
  macos: ".dmg",
  appimage: ".AppImage",
  deb: ".deb",
};

function listPlatformAssets(
  release: Release | null,
): Array<{ kind: PlatformAssetKind; name: string; url: string }> {
  if (!release) return [];
  const assets = release.assets.filter(
    (asset) => !/sha256|sig|latest\.json/i.test(asset.name),
  );
  const targets: Array<{ kind: PlatformAssetKind; pattern: RegExp }> = [
    { kind: "windows", pattern: /\.exe$/i },
    { kind: "macos", pattern: /\.dmg$/i },
    { kind: "appimage", pattern: /\.appimage$/i },
    { kind: "deb", pattern: /\.deb$/i },
  ];
  const out: Array<{ kind: PlatformAssetKind; name: string; url: string }> = [];
  for (const target of targets) {
    const found = assets.find((asset) => target.pattern.test(asset.name));
    if (found) {
      out.push({
        kind: target.kind,
        name: found.name,
        url: found.browser_download_url,
      });
    }
  }
  return out;
}

function extensionAssets(release: Release | null): { chrome?: string; firefox?: string } {
  if (!release) return {};
  const find = (pattern: RegExp) =>
    release.assets.find((asset) => pattern.test(asset.name))?.browser_download_url;
  return {
    chrome: find(/extension.*chrom(e|ium).*\.zip$/i),
    firefox: find(/extension.*firefox.*\.zip$/i),
  };
}

function useRelease() {
  const [release, setRelease] = useState<Release | null>(null);

  useEffect(() => {
    let cancelled = false;
    async function load() {
      try {
        const response = await fetch(API, {
          headers: { Accept: "application/vnd.github+json" },
        });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const data = (await response.json()) as Release;
        if (!cancelled) setRelease(data);
      } catch {
        // The page still works without the API: links fall back to /releases.
      }
    }
    void load();
    return () => {
      cancelled = true;
    };
  }, []);

  return release;
}

interface RepoStats {
  stars: number;
  at: number;
}

function readRepoStats(): RepoStats | null {
  try {
    const raw = window.localStorage.getItem(STATS_KEY);
    if (!raw) return null;
    const value = JSON.parse(raw) as Partial<RepoStats>;
    if (typeof value?.stars !== "number" || !Number.isFinite(value.stars)) {
      return null;
    }
    return { stars: value.stars, at: typeof value.at === "number" ? value.at : 0 };
  } catch {
    return null;
  }
}

/* Live star counter. Cached for half an hour so repeat visits do not spend the
   unauthenticated GitHub quota; a failed fetch keeps the last cached number. */
function useRepoStats(): number | null {
  const [stars, setStars] = useState<number | null>(
    () => readRepoStats()?.stars ?? null,
  );

  useEffect(() => {
    const cached = readRepoStats();
    if (cached && Date.now() - cached.at < STATS_TTL) {
      setStars(cached.stars);
      return;
    }
    const controller = new AbortController();
    async function load() {
      try {
        const response = await fetch(REPO_API, {
          headers: { Accept: "application/vnd.github+json" },
          signal: controller.signal,
        });
        if (!response.ok) throw new Error(`HTTP ${response.status}`);
        const data = (await response.json()) as { stargazers_count?: unknown };
        if (typeof data?.stargazers_count !== "number") return;
        if (controller.signal.aborted) return;
        const next: RepoStats = {
          stars: data.stargazers_count,
          at: Date.now(),
        };
        setStars(next.stars);
        try {
          window.localStorage.setItem(STATS_KEY, JSON.stringify(next));
        } catch {
          // Private mode can block storage; the live number still renders.
        }
      } catch {
        // Keep a stale cached count if there is one; otherwise show no count.
      }
    }
    void load();
    return () => controller.abort();
  }, []);

  return stars;
}

function formatStars(value: number): string {
  if (value < 1000) return String(value);
  return new Intl.NumberFormat("en", {
    notation: "compact",
    maximumFractionDigits: 1,
  })
    .format(value)
    .replace("K", "k")
    .replace("M", "m");
}

function useScrolled(): boolean {
  const [scrolled, setScrolled] = useState(false);
  useEffect(() => {
    const onScroll = () => setScrolled(window.scrollY > 8);
    onScroll();
    window.addEventListener("scroll", onScroll, { passive: true });
    return () => window.removeEventListener("scroll", onScroll);
  }, []);
  return scrolled;
}

function useScrollProgress(): number {
  const [progress, setProgress] = useState(0);
  useEffect(() => {
    let frame = 0;
    const update = () => {
      frame = 0;
      const root = document.documentElement;
      const max = root.scrollHeight - window.innerHeight;
      setProgress(max > 0 ? Math.min(1, Math.max(0, window.scrollY / max)) : 0);
    };
    const schedule = () => {
      if (!frame) frame = requestAnimationFrame(update);
    };
    update();
    window.addEventListener("scroll", schedule, { passive: true });
    window.addEventListener("resize", schedule);
    return () => {
      if (frame) cancelAnimationFrame(frame);
      window.removeEventListener("scroll", schedule);
      window.removeEventListener("resize", schedule);
    };
  }, []);
  return progress;
}

function useReveal(resetKey?: string): void {
  useEffect(() => {
    const nodes = Array.from(document.querySelectorAll<HTMLElement>("[data-reveal]"));
    const reduce =
      window.matchMedia?.("(prefers-reduced-motion: reduce)")?.matches ?? false;
    if (reduce || !("IntersectionObserver" in window)) {
      nodes.forEach((node) => node.classList.add("is-in"));
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting) continue;
          entry.target.classList.add("is-in");
          observer.unobserve(entry.target);
        }
      },
      { threshold: 0.08, rootMargin: "0px 0px -6% 0px" },
    );
    nodes.forEach((node) => observer.observe(node));
    return () => observer.disconnect();
  }, [resetKey]);
}

/* The prerendered pages live at / (English) and /ar/, /ru/, /zh/, /fr/, /hi/;
   ?lang= still wins for previews and the demo iframe. */
function initialLangFromLocation(): Lang {
  if (typeof window === "undefined") return "en";
  const query = new URLSearchParams(window.location.search).get("lang");
  return parseLang(query) ?? langFromPath(window.location.pathname) ?? "en";
}

function storedTheme(): ThemePref | null {
  if (typeof window === "undefined") return null;
  const value = new URLSearchParams(window.location.search).get("theme");
  if (value === "light" || value === "dark" || value === "system") return value;
  try {
    const saved = window.localStorage.getItem("zylra-theme");
    if (saved === "light" || saved === "dark" || saved === "system") return saved;
  } catch {
    // Storage can be unavailable; fall through to the system preference.
  }
  return null;
}

function initialThemePref(): ThemePref {
  return storedTheme() ?? "light";
}

function resolveTheme(pref: ThemePref): Theme {
  if (pref !== "system") return pref;
  if (typeof window === "undefined") return "light";
  return window.matchMedia?.("(prefers-color-scheme: dark)")?.matches ? "dark" : "light";
}

function CopyGlyph() {
  return (
    <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="8.5" y="8.5" width="11" height="11" rx="0" />
      <path d="M15.5 8.5v-2a2 2 0 0 0-2-2h-7a2 2 0 0 0-2 2v7a2 2 0 0 0 2 2h2" />
    </svg>
  );
}

function CheckGlyph() {
  return (
    <svg viewBox="0 0 24 24" width="13" height="13" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m5 12.5 4.5 4.5L19 7" />
    </svg>
  );
}

function GitHubGlyph({ size = 15 }: { size?: number }) {
  return (
    <svg viewBox="0 0 16 16" width={size} height={size} aria-hidden="true">
      <path
        fill="currentColor"
        d="M8 0C3.58 0 0 3.58 0 8c0 3.54 2.29 6.53 5.47 7.59.4.07.55-.17.55-.38 0-.19-.01-.82-.01-1.49-2.01.37-2.53-.49-2.69-.94-.09-.23-.48-.94-.82-1.13-.28-.15-.68-.52-.01-.53.63-.01 1.08.58 1.23.82.72 1.21 1.87.87 2.33.66.07-.52.28-.87.51-1.07-1.78-.2-3.64-.89-3.64-3.95 0-.87.31-1.59.82-2.15-.08-.2-.36-1.02.08-2.12 0 0 .67-.21 2.2.82a7.4 7.4 0 0 1 2-.27c.68 0 1.36.09 2 .27 1.53-1.04 2.2-.82 2.2-.82.44 1.1.16 1.92.08 2.12.51.56.82 1.27.82 2.15 0 3.07-1.87 3.75-3.65 3.95.29.25.54.73.54 1.48 0 1.07-.01 1.93-.01 2.2 0 .21.15.46.55.38A8.01 8.01 0 0 0 16 8c0-4.42-3.58-8-8-8Z"
      />
    </svg>
  );
}

function StarGlyph({ size = 12 }: { size?: number }) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} aria-hidden="true">
      <path
        fill="currentColor"
        d="M12 2.4l2.9 5.9 6.5.95-4.7 4.6 1.1 6.5L12 17.3l-5.8 3.05 1.1-6.5-4.7-4.6 6.5-.95L12 2.4Z"
      />
    </svg>
  );
}

function GlobeGlyph() {
  return (
    <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <circle cx="12" cy="12" r="8.5" />
      <path d="M3.5 12h17" />
      <path d="M12 3.5c2.3 2.4 3.5 5.2 3.5 8.5s-1.2 6.1-3.5 8.5c-2.3-2.4-3.5-5.2-3.5-8.5s1.2-6.1 3.5-8.5Z" />
    </svg>
  );
}

function ChevronGlyph() {
  return (
    <svg viewBox="0 0 16 16" width="11" height="11" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="m4 6 4 4 4-4" />
    </svg>
  );
}

function MenuGlyph({ open }: { open: boolean }) {
  return (
    <svg viewBox="0 0 18 18" width="17" height="17" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
      {open ? (
        <>
          <path d="M4 4l10 10" />
          <path d="M14 4L4 14" />
        </>
      ) : (
        <>
          <path d="M3 5h12" />
          <path d="M3 9h12" />
          <path d="M3 13h12" />
        </>
      )}
    </svg>
  );
}

function ThemeGlyph({ pref }: { pref: ThemePref }) {
  if (pref === "light") {
    return (
      <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
        <circle cx="12" cy="12" r="4" />
        <path d="M12 3.2v2M12 18.8v2M3.2 12h2M18.8 12h2M5.8 5.8l1.4 1.4M16.8 16.8l1.4 1.4M18.2 5.8l-1.4 1.4M7.2 16.8l-1.4 1.4" />
      </svg>
    );
  }
  if (pref === "dark") {
    return (
      <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" aria-hidden="true">
        <path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z" strokeLinejoin="round" />
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 24 24" width="16" height="16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <rect x="3.5" y="4.5" width="17" height="11.5" />
      <path d="M9 20h6M12 16v4" />
    </svg>
  );
}

/* Splits a section heading into its lead copy and the accent phrase that the
   palette paints in cyan. Falls back to the full title when the locale does
   not carry the exact phrase. */
function splitTitleAccent(title: string, accent: string): [string, string] {
  const index = accent ? title.indexOf(accent) : -1;
  if (index === -1) return [title, ""];
  return [title.slice(0, index), title.slice(index)];
}

function SurfacePreview({ index, alt }: { index: number; alt: string }) {
  const shot = SURFACE_PREVIEWS[index];
  return (
    <figure className={`preview-stage${shot.popup ? " preview-stage--popup" : ""}`}>
      <img
        className="preview-shot preview-shot--dark"
        src={`${BASE}${shot.src}`}
        width={shot.width}
        height={shot.height}
        alt={alt}
        decoding="async"
      />
      <img
        className="preview-shot preview-shot--light"
        src={`${BASE}${shot.srcLight}`}
        width={shot.width}
        height={shot.height}
        alt={alt}
        decoding="async"
      />
    </figure>
  );
}

export default function App({
  initialLang,
  initialPage,
}: { initialLang?: Lang; initialPage?: Page } = {}) {
  const [lang, setLang] = useState<Lang>(() => initialLang ?? initialLangFromLocation());
  const [page] = useState<Page>(
    () =>
      initialPage ??
      (typeof window === "undefined" ? "home" : pageFromPath(window.location.pathname)),
  );
  const [themePref, setThemePref] = useState<ThemePref>(initialThemePref);
  const [theme, setTheme] = useState<Theme>(() => resolveTheme(initialThemePref()));
  const [copied, setCopied] = useState(false);
  const [appCopied, setAppCopied] = useState(false);
  const [packageCopied, setPackageCopied] = useState<string | null>(null);
  const [cliCopied, setCliCopied] = useState(false);
  const [langOpen, setLangOpen] = useState(false);
  const langMenuRef = useRef<HTMLDivElement>(null);
  const [menuOpen, setMenuOpen] = useState(false);
  const headerRef = useRef<HTMLElement>(null);
  const menuButtonRef = useRef<HTMLButtonElement>(null);
  const [installOs, setInstallOs] = useState<"linux" | "windows" | "macos">(() => {
    const detected = detectPlatform();
    return detected === "windows" || detected === "macos" ? detected : "linux";
  });
  const [appOs, setAppOs] = useState<"unix" | "windows">(() =>
    detectPlatform() === "windows" ? "windows" : "unix",
  );
  const [cliOs, setCliOs] = useState<"unix" | "windows">(() =>
    detectPlatform() === "windows" ? "windows" : "unix",
  );
  const release = useRelease();
  const stars = useRepoStats();
  const platform = useMemo(detectPlatform, []);
  const t: Copy = copy[lang];
  const hrefFor = (target: Page, hash = "") =>
    `${BASE}${pagePath(lang, target).slice(1)}${hash}`;
  const homeHref = hrefFor("home");
  const helpHref = hrefFor("help");
  const downloadHref = hrefFor("download");
  const extensionHref = hrefFor("extension");
  const scrolled = useScrolled();
  const progress = useScrollProgress();
  useReveal(`${lang}:${page}`);

  useEffect(() => {
    applyDocumentSeo(lang, page === "help" ? HELP_COPY[lang] : copy[lang], page);
  }, [lang, page]);

  const switchLang = (next: Lang) => {
    setLangOpen(false);
    if (next === lang) return;
    setLang(next);
    const url = new URL(window.location.href);
    url.searchParams.delete("lang");
    const nextPath = pathWithLang(url.pathname, next);
    window.history.replaceState(null, "", `${nextPath}${url.search}${url.hash}`);
  };

  useEffect(() => {
    if (!langOpen) return;
    const onPointerDown = (event: PointerEvent) => {
      if (!langMenuRef.current?.contains(event.target as Node)) {
        setLangOpen(false);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      setLangOpen(false);
      langMenuRef.current?.querySelector<HTMLButtonElement>(".lang-trigger")?.focus();
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
    };
  }, [langOpen]);

  useEffect(() => {
    if (!menuOpen) return;
    const media = window.matchMedia?.("(max-width: 1024px)");
    const onPointerDown = (event: PointerEvent) => {
      if (!headerRef.current?.contains(event.target as Node)) {
        setMenuOpen(false);
      }
    };
    const onKeyDown = (event: KeyboardEvent) => {
      if (event.key !== "Escape") return;
      setMenuOpen(false);
      menuButtonRef.current?.focus();
    };
    const onMedia = (event: MediaQueryListEvent) => {
      if (!event.matches) setMenuOpen(false);
    };
    document.addEventListener("pointerdown", onPointerDown);
    document.addEventListener("keydown", onKeyDown);
    media?.addEventListener("change", onMedia);
    return () => {
      document.removeEventListener("pointerdown", onPointerDown);
      document.removeEventListener("keydown", onKeyDown);
      media?.removeEventListener("change", onMedia);
    };
  }, [menuOpen]);

  useEffect(() => {
    const root = document.documentElement;
    const media = window.matchMedia?.("(prefers-color-scheme: dark)");
    const apply = () => {
      const next = resolveTheme(themePref);
      setTheme(next);
      root.dataset.theme = next;
      try {
        window.localStorage.setItem("zylra-theme", themePref);
      } catch {
        // Storage can be unavailable; the preference still applies for this visit.
      }
    };
    apply();
    if (themePref === "system" && media) {
      media.addEventListener("change", apply);
      return () => media.removeEventListener("change", apply);
    }
  }, [themePref]);

  useEffect(() => {
    if (!copied) return;
    const id = window.setTimeout(() => setCopied(false), 2000);
    return () => window.clearTimeout(id);
  }, [copied]);

  useEffect(() => {
    if (!appCopied) return;
    const id = window.setTimeout(() => setAppCopied(false), 2000);
    return () => window.clearTimeout(id);
  }, [appCopied]);

  useEffect(() => {
    if (!cliCopied) return;
    const id = window.setTimeout(() => setCliCopied(false), 2000);
    return () => window.clearTimeout(id);
  }, [cliCopied]);

  const asset = pickAsset(release, platform);
  const platformLabel =
    platform === "windows"
      ? t.platformWindows
      : platform === "macos"
        ? t.platformMac
        : platform === "linux"
          ? t.platformLinux
          : t.platformUnknown;
  const platforms = listPlatformAssets(release);
  const ext = extensionAssets(release);
  const chromeZip = ext.chrome ?? `${BASE}extension/zylra-extension-1.0.6-chrome.zip`;
  const firefoxZip = ext.firefox ?? `${BASE}extension/zylra-extension-1.0.6-firefox.zip`;
  const demoHref = `${DEMO}?demo&theme=${theme}&lang=${lang}`;
  const themeLabel =
    themePref === "light" ? t.light : themePref === "dark" ? t.dark : t.system;

  const benefits: Array<[string, string]> = [
    [t.benefit1Title, t.benefit1Body],
    [t.benefit2Title, t.benefit2Body],
    [t.benefit3Title, t.benefit3Body],
    [t.benefit4Title, t.benefit4Body],
  ];

  const surfaces: Array<[string, string]> = [
    [t.surface1Title, t.surface1Body],
    [t.surface2Title, t.surface2Body],
    [t.surface3Title, t.surface3Body],
  ];

  const [surfacesTitleLead, surfacesTitleAccent] = splitTitleAccent(
    t.surfacesTitle,
    t.surfacesTitleAccent,
  );

  const benefitIcons: GlyphName[] = ["bolt", "queue", "resume", "lock"];
  const surfaceIcons: GlyphName[] = ["window", "cursor", "grid"];

  const steps: Array<[string, string]> = [
    [t.extStep1Title, t.extStep1Body],
    [t.extStep2Title, t.extStep2Body],
    [t.extStep3Title, t.extStep3Body],
    [t.extStep4Title, t.extStep4Body],
  ];

  const faqs: Array<[string, string]> = [
    [t.faq1Q, t.faq1A],
    [t.faq2Q, t.faq2A],
    [t.faq3Q, t.faq3A],
    [t.faq4Q, t.faq4A],
    [t.faq5Q, t.faq5A],
    [t.faq6Q, t.faq6A],
    [t.faq7Q, t.faq7A],
    [t.faq8Q, t.faq8A],
  ];

  function cycleTheme() {
    setThemePref((pref) =>
      pref === "light" ? "dark" : pref === "dark" ? "system" : "light",
    );
  }

  return (
    <div className="site">
      <a className="skip-link" href="#main">
        {t.skipToContent}
      </a>

      <div className="rail" aria-hidden="true">
        <div className="rail-fill" style={{ transform: `scaleX(${progress})` }} />
      </div>

      <header ref={headerRef} className={`site-header${scrolled ? " is-scrolled" : ""}`}>
        <div className="wrap header-inner">
          <a
            className="brand"
            href={page === "home" ? "#top" : homeHref}
            aria-label="Zylra"
            onClick={() => setMenuOpen(false)}
          >
            <ZylraGlyph size={40} className="brand-glyph" title={null} />
            <span className="brand-name">Zylra</span>
          </a>
          <span className="header-divider" aria-hidden="true" />

          <nav className="nav-links" aria-label={t.navLabel}>
            <a href={page === "home" ? "#how" : hrefFor("home", "#how")}>
              {t.navHow}
            </a>
            {NAV.map((item) => (
              <a
                key={item.page}
                href={hrefFor(item.page)}
                aria-current={page === item.page ? "page" : undefined}
              >
                {t[item.key]}
              </a>
            ))}
          </nav>

          <div className="header-controls">
            <a
              className="header-github"
              href={REPO_URL}
              target="_blank"
              rel="noreferrer"
              aria-label={
                stars !== null
                  ? `${t.repoAria} — ${t.repoStarsLabel}: ${stars}`
                  : t.repoAria
              }
              title={
                stars !== null
                  ? `${t.repoStarsLabel}: ${stars}`
                  : t.repoAria
              }
            >
              <GitHubGlyph size={15} />
              <span className="header-github-label">GitHub</span>
              {stars !== null ? (
                <span className="github-stars" dir="ltr">
                  <StarGlyph size={11} />
                  {formatStars(stars)}
                </span>
              ) : null}
            </a>

            <button
              type="button"
              className="theme-pill"
              onClick={cycleTheme}
              data-pref={themePref}
              aria-label={`${t.themeLabel}: ${themeLabel}`}
              title={`${t.themeLabel}: ${themeLabel}`}
            >
              <span className="theme-pill-icon" aria-hidden="true">
                <ThemeGlyph pref={themePref} />
              </span>
              <span className="theme-pill-track" aria-hidden="true">
                <span className="theme-pill-knob" />
              </span>
            </button>

            <div
              className={`lang-picker${langOpen ? " is-open" : ""}`}
              ref={langMenuRef}
            >
              <button
                type="button"
                className="lang-trigger"
                onClick={() => setLangOpen((open) => !open)}
                aria-haspopup="listbox"
                aria-expanded={langOpen}
                aria-label={`${t.langLabel}: ${LANGUAGE_NATIVE[lang]}`}
                title={`${t.langLabel}: ${LANGUAGE_NATIVE[lang]}`}
              >
                <GlobeGlyph />
                <span className="lang-code">{LANGUAGE_SHORT[lang]}</span>
                <span className="lang-caret" aria-hidden="true">
                  <ChevronGlyph />
                </span>
              </button>
              {langOpen ? (
                <div className="lang-menu" role="listbox" aria-label={t.langLabel}>
                  {LANGUAGES.map((item) => (
                    <button
                      key={item}
                      type="button"
                      role="option"
                      aria-selected={item === lang}
                      className={`lang-option${item === lang ? " is-active" : ""}`}
                      onClick={() => switchLang(item)}
                    >
                      <span className="lang-option-code">{LANGUAGE_SHORT[item]}</span>
                      <span className="lang-native" lang={LANGUAGE_HTML[item]} dir={directionFor(item)}>
                        {LANGUAGE_NATIVE[item]}
                      </span>
                      {item === lang ? (
                        <span className="lang-check" aria-hidden="true">
                          <CheckGlyph />
                        </span>
                      ) : null}
                    </button>
                  ))}
                </div>
              ) : null}
            </div>

            <a
              className="header-cta"
              href={downloadHref}
              aria-label={t.navDownload}
              onClick={() => setMenuOpen(false)}
            >
              <DownloadGlyph size={14} />
              <span>{t.navDownload}</span>
            </a>

            <button
              ref={menuButtonRef}
              type="button"
              className="icon-btn nav-toggle"
              onClick={() => setMenuOpen((open) => !open)}
              aria-expanded={menuOpen}
              aria-controls="mobile-nav"
              aria-label={menuOpen ? t.menuClose : t.menuOpen}
              title={menuOpen ? t.menuClose : t.menuOpen}
            >
              <MenuGlyph open={menuOpen} />
            </button>
          </div>
        </div>

        {menuOpen ? (
          <nav id="mobile-nav" className="mobile-nav" aria-label={t.navLabel}>
            <div className="wrap mobile-nav-inner">
              <a
                href={page === "home" ? "#how" : hrefFor("home", "#how")}
                onClick={() => setMenuOpen(false)}
              >
                <span>{t.navHow}</span>
                <span className="mobile-nav-arrow" aria-hidden="true">
                  <ArrowGlyph />
                </span>
              </a>
              {NAV.map((item) => (
                <a
                  key={item.page}
                  href={hrefFor(item.page)}
                  aria-current={page === item.page ? "page" : undefined}
                  onClick={() => setMenuOpen(false)}
                >
                  <span>{t[item.key]}</span>
                  <span className="mobile-nav-arrow" aria-hidden="true">
                    <ArrowGlyph />
                  </span>
                </a>
              ))}
              <a
                className="mobile-nav-cta"
                href={downloadHref}
                onClick={() => setMenuOpen(false)}
              >
                <DownloadGlyph size={15} />
                <span>{t.navDownload}</span>
              </a>
              <div className="mobile-nav-tools">
                <button
                  type="button"
                  className="icon-btn"
                  onClick={cycleTheme}
                  aria-label={`${t.themeLabel}: ${themeLabel}`}
                  title={`${t.themeLabel}: ${themeLabel}`}
                >
                  <ThemeGlyph pref={themePref} />
                </button>
              </div>
            </div>
          </nav>
        ) : null}
      </header>

      <main id="main">
        {page === "help" ? (
          <HelpPage lang={lang} />
        ) : (
          <div className={`page page--${page}`}>
            {page === "home" ? (
              <>
        <section className="hero" id="top">
          <div className="hero-bg" aria-hidden="true">
            <HeroWaves />
          </div>

          <div className="wrap hero-inner">
            <div className="hero-copy">
              <a className="eyebrow announce" href={downloadHref}>
                <span className="ping" aria-hidden="true" />
                <span className="announce-badge">{t.heroBadge}</span>
                <span className="announce-divider" aria-hidden="true" />
                <span className="announce-text">{t.heroEyebrow}</span>
              </a>

              <h1>
                <span>{t.heroTitle1}</span>
                <span className="hero-accent-line">{t.heroTitle2}</span>
              </h1>

              <p className="hero-lead">{t.heroLead}</p>

              <div className="hero-actions">
                <a
                  className="btn-primary"
                  href={asset?.url ?? RELEASES}
                  target="_blank"
                  rel="noreferrer"
                >
                  <span className="btn-icon">
                    <DownloadGlyph />
                  </span>
                  <span className="btn-label">
                    {t.downloadFor} {platformLabel}
                  </span>
                  <span className="btn-arrow">
                    <ArrowGlyph />
                  </span>
                </a>
                <a className="btn-secondary" href={extensionHref}>
                  <span className="btn-disc">
                    <Glyph name="puzzle" size={17} />
                  </span>
                  <span>{t.addToBrowser}</span>
                </a>
              </div>

              <div className="hero-trust">
                <a
                  href={REPO_URL}
                  target="_blank"
                  rel="noreferrer"
                  aria-label={
                    stars !== null
                      ? `${t.repoAria} — ${t.repoStarsLabel}: ${stars}`
                      : t.repoAria
                  }
                >
                  <GitHubGlyph size={16} />
                  <span>{t.heroSource}</span>
                </a>
                {stars !== null ? (
                  <>
                    <span className="trust-sep" aria-hidden="true" />
                    <a
                      className="trust-stars-link"
                      href={`${REPO_URL}/stargazers`}
                      target="_blank"
                      rel="noreferrer"
                      dir="ltr"
                      aria-label={`${t.repoStarsLabel}: ${stars}`}
                    >
                      <StarGlyph size={13} />
                      <span>{formatStars(stars)}</span>
                    </a>
                  </>
                ) : null}
                <span className="trust-sep" aria-hidden="true" />
                <span className="trust-note">{t.heroLicenseNote}</span>
              </div>

              <div className="hero-features">
                <div className="hero-feature">
                  <span className="hero-feature-icon" aria-hidden="true">
                    <Glyph name="bolt" size={22} />
                  </span>
                  <div>
                    <h3>{t.heroFeature1Title}</h3>
                    <p>{t.heroFeature1Body}</p>
                  </div>
                </div>
                <div className="hero-feature">
                  <span className="hero-feature-icon" aria-hidden="true">
                    <Glyph name="shield" size={22} />
                  </span>
                  <div>
                    <h3>{t.heroFeature2Title}</h3>
                    <p>{t.heroFeature2Body}</p>
                  </div>
                </div>
                <div className="hero-feature">
                  <span className="hero-feature-icon" aria-hidden="true">
                    <Glyph name="puzzle" size={22} />
                  </span>
                  <div>
                    <h3>{t.heroFeature3Title}</h3>
                    <p>{t.heroFeature3Body}</p>
                  </div>
                </div>
              </div>
            </div>

            <HeroTiltWindow>
              <img
                className="app-shot app-shot--dark"
                src={`${BASE}screenshots/hero-app-dark.webp`}
                width={2400}
                height={1600}
                alt={t.heroAppAlt}
                fetchPriority="high"
                decoding="async"
              />
              <img
                className="app-shot app-shot--light"
                src={`${BASE}screenshots/hero-app-light.webp`}
                width={2400}
                height={1600}
                alt={t.heroAppAlt}
                decoding="async"
              />
            </HeroTiltWindow>
          </div>

          <a className="hero-down" href="#how" aria-label={t.navHow}>
            <span aria-hidden="true">↓</span>
          </a>
        </section>

        <div className="ticker-band">
          <div className="wrap">
            <div className="ticker-shell">
              <div className="ticker-track">
                {[0, 1].map((group) => (
                  <ul
                    className="ticker-group"
                    key={group}
                    role="list"
                    aria-hidden={group === 1 ? "true" : undefined}
                    aria-label={group === 0 ? t.tickerLabel : undefined}
                  >
                    {TICKER[lang].map((item) => (
                      <li key={item}>
                        <span className="ticker-dot" aria-hidden="true" />
                        {item}
                      </li>
                    ))}
                  </ul>
                ))}
              </div>
            </div>
          </div>
        </div>

        <section className="section" id="how" aria-labelledby="how-title">
          <div className="wrap">
            <header className="section-head" data-reveal>
              <span className="pill">
                <Glyph name="bolt" />
                {t.folioHow}
              </span>
              <h2 id="how-title">{t.benefitsTitle}</h2>
              <p className="section-subline">{t.benefitsLead}</p>
            </header>

            <div className="spec-grid">
              {benefits.map(([title, body], index) => (
                <SpotlightCard
                  className="spec-card"
                  key={title}
                  data-reveal
                  style={{ "--d": `${index * 80}ms` } as CSSProperties}
                >
                  <span className="spec-num mono" dir="ltr">
                    {String(index + 1).padStart(2, "0")}
                  </span>
                  <span className="icon-chip">
                    <Glyph name={benefitIcons[index]} size={20} />
                  </span>
                  <h3>{title}</h3>
                  <p>{body}</p>
                </SpotlightCard>
              ))}
            </div>
          </div>
        </section>

        <section className="section" id="compare" aria-labelledby="compare-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="check" />
                  {t.folioCompare}
                </span>
                <h2 id="compare-title">{t.compareTitle}</h2>
                <p className="panel-lead">{t.compareLead}</p>
              </header>

              <div className="compare-wrap">
                <table className="compare">
                  <thead>
                    <tr>
                      <th scope="col">{t.compareFeature}</th>
                      <th scope="col">{t.compareBrowser}</th>
                      <th scope="col" className="is-zylra">
                        {t.compareZylra}
                      </th>
                    </tr>
                  </thead>
                  <tbody>
                    {COMPARE[lang].map(([feature, browser, zylra]) => (
                      <tr key={feature}>
                        <th scope="row">{feature}</th>
                        <td data-label={t.compareBrowser}>
                          <span>{browser}</span>
                        </td>
                        <td className="is-zylra" data-label={t.compareZylra}>
                          <span className="cmp-val">
                            <span className="cmp-mark" aria-hidden="true">
                              ✓
                            </span>
                            {zylra}
                          </span>
                        </td>
                      </tr>
                    ))}
                  </tbody>
                </table>
              </div>
            </div>
          </div>
        </section>
              </>
            ) : null}
            {page === "features" ? (
              <>
        <section className="section" id="app" aria-labelledby="app-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="window" />
                  {t.folioApp}
                </span>
                <h1 id="app-title">
                  {surfacesTitleLead}
                  <span className="title-accent">{surfacesTitleAccent}</span>
                </h1>
                <p className="panel-lead">{t.surfacesLead}</p>
              </header>

              <div className="feature-rows">
                {surfaces.map(([title, body], index) => (
                  <article
                    className={`feature-row${index % 2 === 1 ? " is-reverse" : ""}`}
                    key={title}
                    data-reveal
                    style={{ "--d": `${index * 70}ms` } as CSSProperties}
                  >
                    <div className="feature-copy">
                      <span className="icon-chip">
                        <Glyph name={surfaceIcons[index]} size={20} />
                      </span>
                      <h3>{title}</h3>
                      <p>{body}</p>
                    </div>
                    <div className="preview-wrap">
                      <TiltedPreview
                        className="preview"
                        baseRotateY={index === 1 ? 5 : -4}
                        baseRotateX={index === 1 ? 2 : 1.5}
                        perspective={index === 1 ? 900 : 1300}
                      >
                        <SurfacePreview index={index} alt={title} />
                      </TiltedPreview>
                    </div>
                  </article>
                ))}
              </div>

              <div className="panel-foot">
                <a
                  className="btn-primary btn-compact"
                  href={demoHref}
                  target="_blank"
                  rel="noreferrer"
                >
                  <span className="btn-label">{t.surfaceLiveLink}</span>
                  <span className="btn-arrow">
                    <ArrowGlyph />
                  </span>
                </a>
              </div>
            </div>
          </div>
        </section>

        <PerfSection t={t} />
              </>
            ) : null}
            {page === "extension" ? (
              <>
        <section className="section" id="extension" aria-labelledby="extension-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="puzzle" />
                  {t.folioExtension}
                </span>
                <h1 id="extension-title">{t.extTitle}</h1>
                <p className="panel-lead">{t.extLead}</p>
              </header>

              <figure className="ext-preview" data-reveal>
                <div className="ext-browser">
                  <div className="ext-browser-bar">
                    <span className="ext-browser-dots" aria-hidden="true">
                      <i />
                      <i />
                      <i />
                    </span>
                    <span className="ext-url" dir="ltr">
                      <Glyph name="lock" size={11} />
                      youtube.com/watch?v=calm-download-manager
                    </span>
                    <span className="ext-puzzle" aria-hidden="true">
                      <Glyph name="puzzle" size={14} />
                    </span>
                  </div>
                  <div className="ext-browser-view">
                    <img
                      className="ext-popup-shot ext-shot--dark"
                      src={`${BASE}screenshots/preview-popup.webp`}
                      width={768}
                      height={1160}
                      alt={t.extPreviewAlt}
                      decoding="async"
                    />
                    <img
                      className="ext-popup-shot ext-shot--light"
                      src={`${BASE}screenshots/preview-popup-light.webp`}
                      width={768}
                      height={1160}
                      alt={t.extPreviewAlt}
                      decoding="async"
                    />
                  </div>
                </div>
              </figure>

              <div className="ext-body">
                <ol className="steps">
                  {steps.map(([title, body], index) => (
                    <li key={title}>
                      <span className="step-num mono" dir="ltr">
                        {String(index + 1).padStart(2, "0")}
                      </span>
                      <div>
                        <h3>{title}</h3>
                        <p>{body}</p>
                        {index === 2 ? (
                          <ul className="path-line" dir="ltr">
                            {CHROMIUM_PATHS.map((path) => (
                              <li key={path}>
                                <code>{path}</code>
                              </li>
                            ))}
                          </ul>
                        ) : null}
                        {index === 3 ? (
                          <ul className="path-line" dir="ltr">
                            <li>
                              <code>{FIREFOX_PATH}</code>
                            </li>
                          </ul>
                        ) : null}
                      </div>
                    </li>
                  ))}
                </ol>

                <div className="matrix-wrap">
                  <table className="matrix">
                    <thead>
                      <tr>
                        <th scope="col">{t.matrixBrowser}</th>
                        <th scope="col">{t.matrixBuild}</th>
                        <th scope="col">{t.matrixDownload}</th>
                      </tr>
                    </thead>
                    <tbody>
                      <tr>
                        <th scope="row">{t.matrixChromium}</th>
                        <td data-label={t.matrixBuild}>
                          {t.matrixChromiumBrowsers}
                        </td>
                        <td data-label={t.matrixDownload}>
                          <a
                            className="btn-small"
                            href={chromeZip}
                            target="_blank"
                            rel="noreferrer"
                          >
                            {t.extChromeZip}
                            <DownloadGlyph size={12} />
                          </a>
                        </td>
                      </tr>
                      <tr>
                        <th scope="row">{t.matrixFirefox}</th>
                        <td data-label={t.matrixBuild}>
                          {t.matrixFirefoxBuild}
                        </td>
                        <td data-label={t.matrixDownload}>
                          <a
                            className="btn-small"
                            href={firefoxZip}
                            target="_blank"
                            rel="noreferrer"
                          >
                            {t.extFirefoxZip}
                            <DownloadGlyph size={12} />
                          </a>
                        </td>
                      </tr>
                      <tr>
                        <th scope="row">{t.matrixSafari}</th>
                        <td data-label={t.matrixBuild}>{t.matrixSafariNote}</td>
                        <td className="matrix-none" data-label={t.matrixDownload}>
                          {t.matrixNone}
                        </td>
                      </tr>
                    </tbody>
                  </table>
                  <p className="matrix-note">{t.extMatrixNote}</p>
                </div>

                <p className="ext-help">
                  <a className="text-link" href={helpHref}>
                    {t.extWindowsHelp}
                    <ArrowGlyph />
                  </a>
                </p>
              </div>

              <SpotlightCard className="managed" data-reveal>
                <div className="managed-copy">
                  <span className="icon-chip">
                    <Glyph name="terminal" size={20} />
                  </span>
                  <h3>{t.extManagedTitle}</h3>
                  <p>{t.extManagedLead}</p>
                  <p className="managed-note">{t.extManagedNote}</p>
                </div>

                <div className="command">
                  <div className="command-head">
                    <span className="command-label">{t.commandLabel}</span>
                    <div className="os-tabs" role="group" aria-label={t.commandLabel}>
                      {(["linux", "windows", "macos"] as const).map((value) => (
                        <button
                          key={value}
                          type="button"
                          aria-pressed={installOs === value}
                          className={installOs === value ? "active" : ""}
                          onClick={() => {
                            setInstallOs(value);
                            setCopied(false);
                          }}
                        >
                          {value === "linux"
                            ? t.platformLinux
                            : value === "windows"
                              ? t.platformWindows
                              : t.platformMac}
                        </button>
                      ))}
                    </div>
                  </div>
                  <div className="command-row">
                    <span className="prompt" aria-hidden="true">
                      $
                    </span>
                    <ShellCommand command={INSTALL_COMMANDS[installOs]} />
                    <button
                      type="button"
                      className={`copy-btn${copied ? " is-copied" : ""}`}
                      onClick={() => {
                        void navigator.clipboard
                          ?.writeText(INSTALL_COMMANDS[installOs])
                          .then(() => setCopied(true))
                          .catch(() => setCopied(false));
                      }}
                    >
                      {copied ? <CheckGlyph /> : <CopyGlyph />}
                      <span>{copied ? t.extCopied : t.extCopy}</span>
                    </button>
                    <span className="sr-only" aria-live="polite">
                      {copied ? t.extCopied : ""}
                    </span>
                  </div>
                </div>
              </SpotlightCard>
            </div>
          </div>
        </section>
              </>
            ) : null}
            {page === "download" ? (
              <>
        <section className="section" id="download" aria-labelledby="download-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="download" />
                  {t.folioDownload}
                </span>
                <h1 id="download-title">
                  {t.dlTitleA}{" "}
                  <span className="accent-red">{t.dlTitleB}</span>
                </h1>
                <p className="panel-lead">{t.dlLead}</p>
              </header>

              <div className="download-body">
                <div className="download-actions">
                  <a
                    className="btn-primary"
                    href={asset?.url ?? RELEASES}
                    target="_blank"
                    rel="noreferrer"
                  >
                    <span className="btn-icon">
                      <DownloadGlyph />
                    </span>
                    <span className="btn-label">
                      {t.downloadFor} {platformLabel}
                    </span>
                    <span className="btn-arrow">
                      <ArrowGlyph />
                    </span>
                  </a>
                  <a
                    className="text-link"
                    href={RELEASES}
                    target="_blank"
                    rel="noreferrer"
                  >
                    {t.dlAll}
                    <ArrowGlyph />
                  </a>
                </div>

                <p className="fine-print">{t.dlNote}</p>

                <ul className="platform-list">
                  {platforms.length > 0 ? (
                    platforms.map((item) => (
                      <li key={item.name}>
                        <a href={item.url} target="_blank" rel="noreferrer">
                          <span className="platform-label">
                            {item.kind === "windows"
                              ? t.platformWindows
                              : item.kind === "macos"
                                ? t.platformMac
                                : item.kind === "appimage"
                                  ? t.platformAppImage
                                  : t.platformDeb}
                          </span>
                          <span className="platform-name mono" dir="ltr">
                            {ASSET_FORMAT[item.kind]}
                          </span>
                        </a>
                      </li>
                    ))
                  ) : (
                    <li>
                      <a href={RELEASES} target="_blank" rel="noreferrer">
                        <span className="platform-label">{t.dlAll}</span>
                        <span className="platform-name mono" dir="ltr">
                          github.com/{REPO}/releases
                        </span>
                      </a>
                    </li>
                  )}
                </ul>
              </div>

              <SpotlightCard className="managed" data-reveal>
                <div className="managed-copy">
                  <span className="icon-chip">
                    <Glyph name="terminal" size={20} />
                  </span>
                  <h3>{t.dlScriptTitle}</h3>
                  <p>{t.dlScriptNote}</p>
                </div>

                <div className="command">
                  <div className="command-head">
                    <span className="command-label">{t.dlScriptLabel}</span>
                    <div
                      className="os-tabs"
                      role="group"
                      aria-label={t.dlScriptLabel}
                    >
                      {(["unix", "windows"] as const).map((value) => (
                        <button
                          key={value}
                          type="button"
                          aria-pressed={appOs === value}
                          className={appOs === value ? "active" : ""}
                          onClick={() => {
                            setAppOs(value);
                            setAppCopied(false);
                          }}
                        >
                          {value === "unix"
                            ? t.cliPlatformUnix
                            : t.platformWindows}
                        </button>
                      ))}
                    </div>
                  </div>
                  <div className="command-row">
                    <span className="prompt" aria-hidden="true">
                      $
                    </span>
                    <ShellCommand command={APP_INSTALL_COMMANDS[appOs]} />
                    <button
                      type="button"
                      className={`copy-btn${appCopied ? " is-copied" : ""}`}
                      onClick={() => {
                        void navigator.clipboard
                          ?.writeText(APP_INSTALL_COMMANDS[appOs])
                          .then(() => setAppCopied(true))
                          .catch(() => setAppCopied(false));
                      }}
                    >
                      {appCopied ? <CheckGlyph /> : <CopyGlyph />}
                      <span>{appCopied ? t.cliCopied : t.cliCopy}</span>
                    </button>
                    <span className="sr-only" aria-live="polite">
                      {appCopied ? t.cliCopied : ""}
                    </span>
                  </div>
                </div>
              </SpotlightCard>

              <SpotlightCard className="managed packages" data-reveal>
                <div className="managed-copy">
                  <span className="icon-chip">
                    <Glyph name="terminal" size={20} />
                  </span>
                  <h3>{t.dlPackagesTitle}</h3>
                  <p>{t.dlPackagesNote}</p>
                </div>

                <div className="package-commands">
                  {(
                    [
                      {
                        manager: "winget",
                        os: t.platformWindows,
                        command: "winget install --id Aetherdz.Zylra -e",
                      },
                      {
                        manager: "Homebrew",
                        os: t.platformMac,
                        command: "brew install --cask aetherdz/tap/zylra",
                      },
                      {
                        manager: "AUR",
                        os: t.platformArch,
                        command: "yay -S zylra-bin",
                      },
                    ] as const
                  ).map((row) => (
                    <div className="command package-command" key={row.manager}>
                      <div className="command-head">
                        <span className="command-label">{row.manager}</span>
                        <span className="package-os">{row.os}</span>
                      </div>
                      <div className="command-row">
                        <span className="prompt" aria-hidden="true">
                          $
                        </span>
                        <ShellCommand command={row.command} />
                        <button
                          type="button"
                          className={`copy-btn${packageCopied === row.manager ? " is-copied" : ""}`}
                          onClick={() => {
                            void navigator.clipboard
                              ?.writeText(row.command)
                              .then(() => setPackageCopied(row.manager))
                              .catch(() => setPackageCopied(null));
                          }}
                        >
                          {packageCopied === row.manager ? <CheckGlyph /> : <CopyGlyph />}
                          <span>
                            {packageCopied === row.manager ? t.cliCopied : t.cliCopy}
                          </span>
                        </button>
                        <span className="sr-only" aria-live="polite">
                          {packageCopied === row.manager ? t.cliCopied : ""}
                        </span>
                      </div>
                    </div>
                  ))}
                </div>
              </SpotlightCard>
            </div>
          </div>
        </section>
              </>
            ) : null}
            {page === "cli" ? (
              <>
        <section className="section" id="cli" aria-labelledby="cli-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="terminal" />
                  {t.folioCli}
                </span>
                <h1 id="cli-title">{t.cliTitle}</h1>
                <p className="panel-lead">{t.cliLead}</p>
              </header>

              <figure className="cli-preview" data-reveal>
                <img
                  src={`${BASE}screenshots/cli-preview.webp`}
                  width={1800}
                  height={1056}
                  alt={t.cliPreviewAlt}
                  decoding="async"
                />
              </figure>

              <div className="cli-body">
                <div className="cli-install">
                  <div className="command">
                    <div className="command-head">
                      <span className="command-label">{t.cliInstallLabel}</span>
                      <div className="os-tabs" role="group" aria-label={t.cliInstallLabel}>
                        {(["unix", "windows"] as const).map((value) => (
                          <button
                            key={value}
                            type="button"
                            aria-pressed={cliOs === value}
                            className={cliOs === value ? "active" : ""}
                            onClick={() => {
                              setCliOs(value);
                              setCliCopied(false);
                            }}
                          >
                            {value === "unix" ? t.cliPlatformUnix : t.platformWindows}
                          </button>
                        ))}
                      </div>
                    </div>
                    <div className="command-row">
                      <span className="prompt" aria-hidden="true">
                        $
                      </span>
                      <ShellCommand command={CLI_INSTALL_COMMANDS[cliOs]} />
                      <button
                        type="button"
                        className={`copy-btn${cliCopied ? " is-copied" : ""}`}
                        onClick={() => {
                          void navigator.clipboard
                            ?.writeText(CLI_INSTALL_COMMANDS[cliOs])
                            .then(() => setCliCopied(true))
                            .catch(() => setCliCopied(false));
                        }}
                      >
                        {cliCopied ? <CheckGlyph /> : <CopyGlyph />}
                        <span>{cliCopied ? t.cliCopied : t.cliCopy}</span>
                      </button>
                      <span className="sr-only" aria-live="polite">
                        {cliCopied ? t.cliCopied : ""}
                      </span>
                    </div>
                  </div>

                  <p className="cli-note">{t.cliNote}</p>
                  <p className="cli-docs">
                    <a
                      className="text-link"
                      href={CLI_DOCS}
                      target="_blank"
                      rel="noreferrer"
                    >
                      {t.cliDocsLink}
                      <ArrowGlyph />
                    </a>
                  </p>
                </div>

                <div className="cli-examples">
                  <div className="command cli-plate">
                    <div className="command-head">
                      <span className="command-label">{t.cliExamplesTitle}</span>
                    </div>
                    <ul className="cli-lines">
                      {CLI_EXAMPLES.map((item) => (
                        <li key={item.command}>
                          <code dir="ltr">
                            <span className="cli-prompt" aria-hidden="true">
                              $
                            </span>{" "}
                            {item.command}
                          </code>
                          <span className="cli-hint">{t[item.hint]}</span>
                        </li>
                      ))}
                    </ul>
                  </div>
                </div>
              </div>
            </div>
          </div>
        </section>
              </>
            ) : null}
            {page === "faq" ? (
              <>
        <section className="section" id="faq" aria-labelledby="faq-title">
          <div className="wrap">
            <div className="panel" data-reveal>
              <header className="panel-head">
                <span className="pill">
                  <Glyph name="heart" />
                  {t.folioFaq}
                </span>
                <h1 id="faq-title">{t.faqTitle}</h1>
                <p className="panel-lead">{t.faqLead}</p>
              </header>

              <div className="faq-list">
                {faqs.map(([question, answer], index) => (
                  <details key={question}>
                    <summary>
                      <span className="faq-num mono" dir="ltr">
                        {String(index + 1).padStart(2, "0")}
                      </span>
                      <span className="faq-q">{question}</span>
                      <span className="faq-plus" aria-hidden="true">
                        +
                      </span>
                    </summary>
                    <div className="faq-a">
                      <p>{answer}</p>
                    </div>
                  </details>
                ))}
              </div>
            </div>
          </div>
        </section>
              </>
            ) : null}
          </div>
        )}
      </main>

      <footer className="site-footer">
        <FooterWaves />
        <div className="wrap footer-grid">
          <div className="footer-brand">
            <BrandMark size={36} className="brand-mark" title={null} />
            <div>
              <strong>Zylra</strong>
              <p>{t.footerTagline}</p>
              <a
                className="text-link footer-source"
                href={REPO_URL}
                target="_blank"
                rel="noreferrer"
                aria-label={
                  stars !== null
                    ? `${t.repoAria} — ${t.repoStarsLabel}: ${stars}`
                    : t.repoAria
                }
              >
                <GitHubGlyph size={14} />
                {t.heroSource}
                {stars !== null ? (
                  <span className="trust-stars" dir="ltr">
                    <StarGlyph size={11} />
                    {formatStars(stars)}
                  </span>
                ) : null}
              </a>
            </div>
          </div>

          <div className="footer-col footer-product">
            <span className="footer-title">{t.footerProduct}</span>
            <a href={`${homeHref}#how`}>{t.navHow}</a>
            <a href={hrefFor("features")}>{t.navApp}</a>
            <a href={hrefFor("extension")}>{t.navExtension}</a>
            <a href={hrefFor("download")}>{t.navDownload}</a>
          </div>

          <div className="footer-col footer-resources">
            <span className="footer-title">{t.footerResources}</span>
            <a href={`${REPO_URL}#readme`} target="_blank" rel="noreferrer">
              {t.footerDocs}
            </a>
            <a href={RELEASES} target="_blank" rel="noreferrer">
              {t.footerReleases}
            </a>
            <a
              href={`${REPO_URL}/blob/main/LICENSE`}
              target="_blank"
              rel="noreferrer"
            >
              {t.footerLicenseLink}
            </a>
            <a href={`${REPO_URL}/issues`} target="_blank" rel="noreferrer">
              {t.footerIssues}
            </a>
            <a href={helpHref}>{t.footerHelp}</a>
            <a href={hrefFor("cli")}>{t.navCli}</a>
          </div>

          <div className="footer-col footer-install">
            <span className="footer-title">{t.footerInstall}</span>
            <a href={RELEASES} target="_blank" rel="noreferrer">
              {t.platformLinux}
            </a>
            <a href={RELEASES} target="_blank" rel="noreferrer">
              {t.platformWindows}
            </a>
            <a href={RELEASES} target="_blank" rel="noreferrer">
              {t.platformMac}
            </a>
          </div>
        </div>

        <div className="wrap footer-bottom">
          <span>
            © {new Date().getFullYear()} Zylra · {t.footerRights}
          </span>
          <span className="footer-meta">{t.footerOpenSource}</span>
        </div>

        <div className="footer-wordmark" aria-hidden="true">
          {lang === "ar" ? "زيلرا" : "Zylra"}
        </div>
      </footer>
    </div>
  );
}