import { useEffect, useRef, useState } from "react";
import { ZylraGlyph } from "./BrandMark";
import { ArrowGlyph } from "./ui";
import docsData from "./docs.generated.json";
import { applyDocsSeo } from "./docsSeo";

interface DocTocEntry {
  id: string;
  text: string;
  depth: number;
}

interface DocEntry {
  slug: string;
  file: string;
  group: string;
  label: string;
  title: string;
  summary: string;
  toc: DocTocEntry[];
  html: string;
}

interface DocsData {
  groups: Array<{ id: string; title: string }>;
  docs: DocEntry[];
}

const DATA = docsData as DocsData;
const DOCS = DATA.docs;
const GROUPS = DATA.groups;
const BASE = import.meta.env.BASE_URL;
const REPO_URL = "https://github.com/Aetherdz/zylra";

type DocsPref = "light" | "dark" | "system";

/** Which documentation page a pathname names: undefined for no docs route,
    null for the index and the slug for one page. Unknown slugs fall through
    to the rest of the site. */
export function docsRouteFromPath(pathname: string): string | null | undefined {
  const match = /\/docs(?:\/([a-z0-9-]+))?\/?$/.exec(pathname);
  if (!match) return undefined;
  if (match[1] && !DOCS.some((doc) => doc.slug === match[1])) return undefined;
  return match[1] ?? null;
}

function docsHref(slug: string | null): string {
  return `${BASE}docs/${slug ? `${slug}/` : ""}`;
}

function withBase(html: string): string {
  return html.replaceAll('href="/docs/', `href="${BASE}docs/`);
}

function sourceUrl(file: string): string {
  return `${REPO_URL}/blob/main/${file}`;
}

function docNumber(slug: string): string {
  const index = DOCS.findIndex((doc) => doc.slug === slug);
  return String(index + 1).padStart(2, "0");
}

function storedPref(): DocsPref {
  if (typeof window === "undefined") return "light";
  const query = new URLSearchParams(window.location.search).get("theme");
  if (query === "light" || query === "dark" || query === "system") return query;
  try {
    const saved = window.localStorage.getItem("zylra-theme");
    if (saved === "light" || saved === "dark" || saved === "system") return saved;
  } catch {
    // Storage can be unavailable; fall through to the default.
  }
  return "light";
}

function ThemeIcon({ theme }: { theme: "light" | "dark" }) {
  if (theme === "dark") {
    return (
      <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
        <path d="M20 14.5A8.5 8.5 0 0 1 9.5 4a8.5 8.5 0 1 0 10.5 10.5Z" />
      </svg>
    );
  }
  return (
    <svg viewBox="0 0 24 24" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" aria-hidden="true">
      <circle cx="12" cy="12" r="4" />
      <path d="M12 3.2v2M12 18.8v2M3.2 12h2M18.8 12h2M5.8 5.8l1.4 1.4M16.8 16.8l1.4 1.4M18.2 5.8l-1.4 1.4M7.2 16.8l-1.4 1.4" />
    </svg>
  );
}

function DocsNav({ current }: { current: string | null }) {
  return (
    <nav className="docs-nav" aria-label="Documentation pages">
      {GROUPS.map((group) => (
        <div className="docs-group" key={group.id}>
          <span className="docs-group-title">{group.title}</span>
          <ul>
            {DOCS.filter((doc) => doc.group === group.id).map((doc) => {
              const active = doc.slug === current;
              return (
                <li key={doc.slug}>
                  <a
                    href={docsHref(doc.slug)}
                    className={active ? "is-current" : undefined}
                    aria-current={active ? "page" : undefined}
                  >
                    <span className="docs-num" aria-hidden="true">
                      {docNumber(doc.slug)}
                    </span>
                    <span>{doc.label}</span>
                  </a>
                </li>
              );
            })}
          </ul>
        </div>
      ))}
    </nav>
  );
}

function TocList({ toc }: { toc: DocTocEntry[] }) {
  return (
    <ul>
      {toc.map((entry) => (
        <li key={entry.id} className={entry.depth === 3 ? "is-sub" : undefined}>
          <a href={`#${entry.id}`}>{entry.text}</a>
        </li>
      ))}
    </ul>
  );
}

/* The /docs/ section: a paper-and-ink manual rendered from the repository's
   docs/*.md files by scripts/docs-sync.mjs. It has its own masthead and
   footer instead of the navy site chrome, and never uses the site's cyan
   surfaces: white paper, black ink, one cyan/coral hairline. */
export default function DocsPage({ slug = null }: { slug?: string | null }) {
  const doc = slug ? DOCS.find((entry) => entry.slug === slug) ?? null : null;
  const [pref, setPref] = useState<DocsPref>(storedPref);
  const [theme, setTheme] = useState<"light" | "dark">(() => {
    if (typeof window === "undefined") return "light";
    if (pref === "system") {
      return window.matchMedia?.("(prefers-color-scheme: dark)")?.matches ? "dark" : "light";
    }
    return pref === "dark" ? "dark" : "light";
  });
  const bodyRef = useRef<HTMLElement>(null);

  useEffect(() => {
    applyDocsSeo(slug);
  }, [slug]);

  useEffect(() => {
    const root = document.documentElement;
    const media = window.matchMedia?.("(prefers-color-scheme: dark)");
    const apply = () => {
      const resolved = pref === "system" ? (media?.matches ? "dark" : "light") : pref;
      setTheme(resolved);
      root.dataset.theme = resolved;
      try {
        window.localStorage.setItem("zylra-theme", pref);
      } catch {
        // Storage can be unavailable; the preference still applies for this visit.
      }
    };
    apply();
    if (pref === "system" && media) {
      media.addEventListener("change", apply);
      return () => media.removeEventListener("change", apply);
    }
  }, [pref]);

  useEffect(() => {
    const root = bodyRef.current;
    if (!root) return;
    const onClick = (event: MouseEvent) => {
      const target = event.target as HTMLElement | null;
      const button = target?.closest<HTMLButtonElement>(".doc-copy");
      if (!button || !root.contains(button)) return;
      const code = button.closest(".doc-code")?.querySelector("pre code");
      if (!code) return;
      void navigator.clipboard
        ?.writeText(code.textContent ?? "")
        .then(() => {
          button.textContent = "Copied";
          button.classList.add("is-copied");
          window.setTimeout(() => {
            button.textContent = "Copy";
            button.classList.remove("is-copied");
          }, 1600);
        })
        .catch(() => undefined);
    };
    root.addEventListener("click", onClick);
    return () => root.removeEventListener("click", onClick);
  }, [slug]);

  const index = doc ? DOCS.indexOf(doc) : -1;
  const prev = index > 0 ? DOCS[index - 1] : null;
  const next = index >= 0 && index < DOCS.length - 1 ? DOCS[index + 1] : null;
  const groupTitle = doc
    ? GROUPS.find((group) => group.id === doc.group)?.title ?? doc.group
    : "";
  const nextTheme = theme === "dark" ? "light" : "dark";

  return (
    <div className="docs-shell" lang="en" dir="ltr">
      <a className="docs-skip" href="#main">
        Skip to content
      </a>

      <header className="docs-masthead">
        <div className="docs-masthead-inner">
          <a className="docs-brand" href={BASE} aria-label="Zylra">
            <ZylraGlyph size={24} className="docs-brand-glyph" />
            <span className="docs-brand-name">Zylra</span>
            <span className="docs-brand-rule" aria-hidden="true" />
            <span className="docs-brand-docs">Documentation</span>
          </a>
          <nav className="docs-topnav" aria-label="Documentation header">
            <a
              href={docsHref(null)}
              className={slug === null ? "is-current" : undefined}
              aria-current={slug === null ? "page" : undefined}
            >
              Index
            </a>
            <a href={docsHref("install")}>Install</a>
            <a href={docsHref("cli")}>CLI</a>
            <a href={`${BASE}faq/`}>FAQ</a>
            <a href={REPO_URL} target="_blank" rel="noreferrer">
              GitHub
            </a>
          </nav>
          <button
            type="button"
            className="docs-theme"
            onClick={() => setPref(nextTheme)}
            aria-label={`Switch to ${nextTheme} theme`}
            title={`Switch to ${nextTheme} theme`}
          >
            <ThemeIcon theme={theme} />
            <span>{theme === "dark" ? "Dark" : "Light"}</span>
          </button>
        </div>
      </header>

      {doc ? (
        <div className="docs-layout">
          <aside className="docs-side">
            <DocsNav current={doc.slug} />
            <div className="docs-side-note">
              <span className="docs-group-title">Source</span>
              <p>
                Every page here is rendered from a file in the repository&apos;s{" "}
                <code>docs/</code> folder.
              </p>
              <a href={`${REPO_URL}/tree/main/docs`} target="_blank" rel="noreferrer">
                docs/ on GitHub
                <ArrowGlyph />
              </a>
            </div>
          </aside>

          <main className="docs-main" id="main">
            <details className="docs-drawer">
              <summary>Documentation menu</summary>
              <DocsNav current={doc.slug} />
            </details>

            <nav className="docs-crumbs" aria-label="Breadcrumb">
              <a href={docsHref(null)}>Documentation</a>
              <span aria-hidden="true">/</span>
              <span aria-current="page">{doc.label}</span>
            </nav>

            <header className="docs-head">
              <span className="docs-eyebrow">
                <i aria-hidden="true" />
                {groupTitle} · {docNumber(doc.slug)}
              </span>
              <h1>{doc.title}</h1>
              <p className="docs-summary">{doc.summary}</p>
            </header>

            {doc.toc.length > 0 ? (
              <details className="docs-toc-inline">
                <summary>On this page</summary>
                <TocList toc={doc.toc} />
              </details>
            ) : null}

            <article
              className="doc-body"
              ref={bodyRef}
              dangerouslySetInnerHTML={{ __html: withBase(doc.html) }}
            />

            <footer className="docs-pager">
              <a
                className="docs-source"
                href={sourceUrl(doc.file)}
                target="_blank"
                rel="noreferrer"
              >
                <span className="docs-source-label">Source</span>
                <code>{doc.file}</code>
                <ArrowGlyph />
              </a>
              <nav className="docs-prevnext" aria-label="Documentation pages">
                {prev ? (
                  <a className="docs-prev" href={docsHref(prev.slug)}>
                    <span className="docs-prev-label">Previous</span>
                    <span className="docs-prev-title">{prev.label}</span>
                  </a>
                ) : (
                  <span />
                )}
                {next ? (
                  <a className="docs-next" href={docsHref(next.slug)}>
                    <span className="docs-prev-label">Next</span>
                    <span className="docs-prev-title">{next.label}</span>
                  </a>
                ) : null}
              </nav>
            </footer>
          </main>

          <aside className="docs-toc">
            {doc.toc.length > 0 ? (
              <nav aria-label="On this page">
                <span className="docs-group-title">On this page</span>
                <TocList toc={doc.toc} />
              </nav>
            ) : null}
          </aside>
        </div>
      ) : (
        <main className="docs-index" id="main">
          <header className="docs-index-head">
            <span className="docs-eyebrow">
              <i aria-hidden="true" />
              Documentation · docs/
            </span>
            <h1>The manual, in black and white.</h1>
            <p className="docs-summary">
              How Zylra is installed, scripted, deployed across browsers, signed
              and licensed. Every page below is rendered from a Markdown file in
              the repository&apos;s <code>docs/</code> folder, so the site and
              the repository cannot drift.
            </p>
          </header>

          <div className="docs-split" aria-hidden="true">
            <i />
            <i />
          </div>

          {GROUPS.map((group) => {
            const entries = DOCS.filter((entry) => entry.group === group.id);
            return (
              <section
                className="docs-index-group"
                key={group.id}
                aria-labelledby={`docs-group-${group.id}`}
              >
                <div className="docs-index-group-head">
                  <h2 id={`docs-group-${group.id}`}>{group.title}</h2>
                  <span className="docs-index-count">
                    {String(entries.length).padStart(2, "0")} files
                  </span>
                </div>
                <div className="docs-cards">
                  {entries.map((entry) => {
                    const position = DOCS.indexOf(entry);
                    return (
                      <a
                        className={`docs-card${position % 2 === 1 ? " is-ink" : ""}`}
                        href={docsHref(entry.slug)}
                        key={entry.slug}
                      >
                        <span className="docs-card-top">
                          <span className="docs-num">{docNumber(entry.slug)}</span>
                          <span className="docs-card-file">{entry.file}</span>
                        </span>
                        <span className="docs-card-title">{entry.label}</span>
                        <span className="docs-card-body">{entry.summary}</span>
                        <span className="docs-card-foot">
                          <span>{entry.title}</span>
                          <span className="docs-card-arrow" aria-hidden="true">
                            <ArrowGlyph />
                          </span>
                        </span>
                      </a>
                    );
                  })}
                </div>
              </section>
            );
          })}
        </main>
      )}

      <footer className="docs-foot">
        <div className="docs-foot-inner">
          <span className="docs-foot-brand">
            <ZylraGlyph size={18} />
            Zylra Documentation
          </span>
          <nav aria-label="Footer">
            <a href={BASE}>Home</a>
            <a href={docsHref(null)}>All docs</a>
            <a href={`${BASE}download/`}>Download</a>
            <a href={`${BASE}faq/`}>FAQ</a>
            <a href={REPO_URL} target="_blank" rel="noreferrer">
              GitHub
            </a>
          </nav>
          <span className="docs-foot-note">
            MIT · rendered from <code>docs/</code>
          </span>
        </div>
      </footer>
    </div>
  );
}
