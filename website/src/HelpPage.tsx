import { HELP_COPY, pagePath, type Lang } from "./i18n";
import { ArrowGlyph, DownloadGlyph, Glyph, ShellCommand } from "./ui";

const BASE = import.meta.env.BASE_URL;

const WINDOWS_SCRIPT =
  "irm https://zylra.aether-dz.cv/extension/install-windows.ps1 | iex";

const POLICY_PATH =
  "HKLM\\Software\\Policies\\BraveSoftware\\Brave\\ExtensionSettings\\dhfhlcilgilbljmnfnoikfedcnmgopmn";
const POLICY_TEMPLATE = "HKLM\\Software\\Policies\\<browser>\\ExtensionSettings";
const UNPACKED_PATH = "%APPDATA%\\app.zylra.desktop\\extension-unpacked";
const DOCS_URL =
  "https://github.com/Aetherdz/zylra/blob/main/docs/extension/windows-install.md";

/* The Windows extension help article (/windows-extension-help/ and its five
   translations). Prerendered with its own title, description, hreflang and
   JSON-LD graph by entry-server.tsx; the client hydrates the same markup. */
export default function HelpPage({ lang }: { lang: Lang }) {
  const h = HELP_COPY[lang];
  const pageHref = (page: "home" | "extension" | "download") =>
    `${BASE}${pagePath(lang, page).replace(/^\//, "")}`;
  const homeHref = pageHref("home");
  const extensionHref = pageHref("extension");
  const downloadHref = pageHref("download");

  const steps: Array<[string, string, string | null]> = [
    [h.step1Title, h.step1Body, null],
    [h.step2Title, h.step2Body, null],
    [h.step3Title, h.step3Body, POLICY_TEMPLATE],
    [h.step4Title, h.step4Body, null],
    [h.step5Title, h.step5Body, UNPACKED_PATH],
  ];

  return (
    <article className="help">
      <div className="wrap">
        <nav className="help-crumbs" aria-label={h.eyebrow}>
          <a href={homeHref}>{h.crumbHome}</a>
          <span aria-hidden="true">/</span>
          <a href={extensionHref}>{h.crumbExtension}</a>
          <span aria-hidden="true">/</span>
          <span aria-current="page">{h.crumbHelp}</span>
        </nav>

        <header className="help-hero" data-reveal>
          <span className="pill">
            <Glyph name="puzzle" />
            {h.eyebrow}
          </span>
          <h1>{h.title}</h1>
          <p className="help-lead">{h.lead}</p>
          <p className="help-updated">{h.updated}</p>
        </header>

        <div className="help-layout">
          <div className="help-sections">
            <section className="help-card" aria-labelledby="help-why">
              <span className="help-num mono" dir="ltr">
                01
              </span>
              <h2 id="help-why">{h.whyTitle}</h2>
              <p className="help-intro">{h.whyLead}</p>
              <div className="help-reasons">
                <div className="help-reason">
                  <h3>{h.reason1Title}</h3>
                  <p>{h.reason1Body}</p>
                  <div className="path-line" dir="ltr">
                    <code>{POLICY_PATH}</code>
                  </div>
                </div>
                <div className="help-reason">
                  <h3>{h.reason2Title}</h3>
                  <p>{h.reason2Body}</p>
                </div>
              </div>
            </section>

            <section className="help-card" aria-labelledby="help-fix">
              <span className="help-num mono" dir="ltr">
                02
              </span>
              <h2 id="help-fix">{h.fixTitle}</h2>
              <p className="help-intro">{h.fixLead}</p>
              <ol className="steps help-steps">
                {steps.map(([title, body, code], index) => (
                  <li key={title} id={`help-step-${index + 1}`}>
                    <span className="step-num mono" dir="ltr">
                      {String(index + 1).padStart(2, "0")}
                    </span>
                    <div>
                      <h3>{title}</h3>
                      <p>{body}</p>
                      {code ? (
                        <div className="path-line" dir="ltr">
                          <code>{code}</code>
                        </div>
                      ) : null}
                    </div>
                  </li>
                ))}
              </ol>
            </section>

            <section className="help-card" aria-labelledby="help-still">
              <span className="help-num mono" dir="ltr">
                03
              </span>
              <h2 id="help-still">{h.stillTitle}</h2>
              <ul className="help-notes">
                <li>{h.still1}</li>
                <li>{h.still2}</li>
                <li>{h.still3}</li>
              </ul>
              <div className="command help-command">
                <div className="command-head">
                  <span className="command-label">{h.scriptLabel}</span>
                </div>
                <div className="command-row">
                  <span className="prompt" aria-hidden="true">
                    &gt;
                  </span>
                  <ShellCommand command={WINDOWS_SCRIPT} />
                </div>
              </div>
              <p className="help-docs">
                <a
                  className="text-link"
                  href={DOCS_URL}
                  target="_blank"
                  rel="noreferrer"
                >
                  {h.docsLink}
                  <ArrowGlyph />
                </a>
              </p>
            </section>

            <div className="help-ctas" data-reveal>
              <a className="btn-primary" href={downloadHref}>
                <span className="btn-icon">
                  <DownloadGlyph />
                </span>
                <span className="btn-label">{h.ctaDownload}</span>
                <span className="btn-arrow">
                  <ArrowGlyph />
                </span>
              </a>
              <a className="btn-secondary" href={extensionHref}>
                <span className="btn-disc">
                  <ArrowGlyph />
                </span>
                <span>{h.ctaExtension}</span>
              </a>
            </div>
          </div>

          <aside className="help-aside">
            <figure className="help-shot" data-reveal>
              <div className="help-shot-bar">
                <span className="help-shot-dots" aria-hidden="true">
                  <i />
                  <i />
                  <i />
                </span>
                <span className="help-shot-badge">{h.shotBadge}</span>
              </div>
              <div className="help-shot-frame">
                <img
                  src={`${BASE}help/windows-not-written.jpg`}
                  width={403}
                  height={192}
                  alt={h.shotAlt}
                  decoding="async"
                />
              </div>
              <figcaption>{h.shotCaption}</figcaption>
            </figure>

            <div className="help-after" data-reveal>
              <div className="help-after-label">
                <span className="help-after-dot" aria-hidden="true" />
                {h.afterLabel}
              </div>
              <div className="help-result">
                <div className="help-result-head">
                  <strong>{h.cardTitle}</strong>
                </div>
                <div className="help-result-row">
                  <span className="help-result-browser" dir="ltr">
                    {h.cardBrowser}
                  </span>
                  <span className="help-result-status">{h.cardStatus}</span>
                  <span className="help-result-btn">{h.cardButton}</span>
                </div>
                <code className="help-result-path" dir="ltr">
                  {POLICY_PATH}
                </code>
                <p className="help-result-note">{h.cardElevated}</p>
                <div className="help-result-unpacked">
                  <strong>{h.cardUnpackedTitle}</strong>
                  <p>{h.cardUnpackedHint}</p>
                  <code dir="ltr">{UNPACKED_PATH}</code>
                </div>
              </div>
              <p className="help-after-note">{h.afterNote}</p>
            </div>
          </aside>
        </div>
      </div>
    </article>
  );
}
