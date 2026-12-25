/**
 * Diagonal studio waves for the site, drawn with the app's geometry and tinted
 * by the active site palette (--accent, --accent-bright, --accent-3) so the
 * motif follows Hum, Folio, Tenth and Argot in both light and dark themes.
 * Pure decoration, hidden from assistive tech and never interactive.
 */
export function SiteWaves() {
  return (
    <div className="site-waves" aria-hidden="true">
      <svg viewBox="0 0 900 340" preserveAspectRatio="xMaxYMin slice" focusable="false">
        <defs>
          <linearGradient id="sw-glow" x1="1" y1="0" x2="0" y2="1">
            <stop offset="0" style={{ stopColor: "var(--accent)" }} stopOpacity="0.18" />
            <stop offset="0.55" style={{ stopColor: "var(--accent)" }} stopOpacity="0.05" />
            <stop offset="1" style={{ stopColor: "var(--accent)" }} stopOpacity="0" />
          </linearGradient>
          <linearGradient id="sw-a" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" style={{ stopColor: "var(--accent-3)" }} stopOpacity="0" />
            <stop offset="0.5" style={{ stopColor: "var(--accent-3)" }} stopOpacity="0.16" />
            <stop offset="0.86" style={{ stopColor: "var(--accent-bright)" }} stopOpacity="0.22" />
            <stop offset="1" style={{ stopColor: "var(--accent-bright)" }} stopOpacity="0.04" />
          </linearGradient>
          <linearGradient id="sw-b" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" style={{ stopColor: "var(--accent)" }} stopOpacity="0" />
            <stop offset="0.42" style={{ stopColor: "var(--accent)" }} stopOpacity="0.2" />
            <stop offset="0.82" style={{ stopColor: "var(--accent-bright)" }} stopOpacity="0.3" />
            <stop offset="1" style={{ stopColor: "var(--accent-bright)" }} stopOpacity="0.05" />
          </linearGradient>
          <linearGradient id="sw-c" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" style={{ stopColor: "var(--accent-3)" }} stopOpacity="0" />
            <stop offset="0.5" style={{ stopColor: "var(--accent-3)" }} stopOpacity="0.16" />
            <stop offset="0.88" style={{ stopColor: "var(--accent-2)" }} stopOpacity="0.2" />
            <stop offset="1" style={{ stopColor: "var(--accent-2)" }} stopOpacity="0.03" />
          </linearGradient>
          <linearGradient id="sw-d" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" style={{ stopColor: "var(--accent-3)" }} stopOpacity="0" />
            <stop offset="0.55" style={{ stopColor: "var(--accent)" }} stopOpacity="0.22" />
            <stop offset="1" style={{ stopColor: "var(--accent-bright)" }} stopOpacity="0.05" />
          </linearGradient>
          <linearGradient id="sw-streak" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" style={{ stopColor: "var(--accent-bright)" }} stopOpacity="0" />
            <stop offset="0.5" style={{ stopColor: "var(--accent-hover)" }} stopOpacity="0.5" />
            <stop offset="1" style={{ stopColor: "var(--accent-hover)" }} stopOpacity="0" />
          </linearGradient>
        </defs>
        <rect width="900" height="340" fill="url(#sw-glow)" />
        {/* Diagonal sheets rising from lower-left to upper-right. */}
        <polygon points="20,340 285,0 415,0 150,340" fill="url(#sw-a)" />
        <polygon points="200,340 465,0 625,0 360,340" fill="url(#sw-b)" />
        <polygon points="430,340 695,0 865,0 600,340" fill="url(#sw-c)" />
        <polygon points="700,340 900,83 900,263 840,340" fill="url(#sw-d)" opacity="0.7" />
        {/* Thin lit streak + faint ripple rings in the top corner. */}
        <polygon points="300,340 570,0 578,0 308,340" fill="url(#sw-streak)" />
        <g fill="none" style={{ stroke: "var(--accent-bright)" }} strokeWidth="1">
          <circle cx="742" cy="52" r="86" opacity="0.12" />
          <circle cx="742" cy="52" r="132" opacity="0.09" />
          <circle cx="742" cy="52" r="184" opacity="0.06" />
          <circle cx="742" cy="52" r="244" opacity="0.04" />
        </g>
      </svg>
    </div>
  );
}

export function FooterWaves() {
  return (
    <div className="footer-waves" aria-hidden="true">
      <svg viewBox="0 0 236 520" preserveAspectRatio="xMinYMax slice" focusable="false">
        <defs>
          <linearGradient id="fw-glow" x1="0" y1="1" x2="0.7" y2="0">
            <stop offset="0" style={{ stopColor: "var(--accent)" }} stopOpacity="0.18" />
            <stop offset="0.6" style={{ stopColor: "var(--accent)" }} stopOpacity="0.05" />
            <stop offset="1" style={{ stopColor: "var(--accent)" }} stopOpacity="0" />
          </linearGradient>
          <linearGradient id="fw-a" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" style={{ stopColor: "var(--accent-3)" }} stopOpacity="0.06" />
            <stop offset="0.5" style={{ stopColor: "var(--accent-3)" }} stopOpacity="0.22" />
            <stop offset="1" style={{ stopColor: "var(--accent-bright)" }} stopOpacity="0.34" />
          </linearGradient>
          <linearGradient id="fw-b" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" style={{ stopColor: "var(--accent)" }} stopOpacity="0.05" />
            <stop offset="0.55" style={{ stopColor: "var(--accent)" }} stopOpacity="0.2" />
            <stop offset="1" style={{ stopColor: "var(--accent-2)" }} stopOpacity="0.28" />
          </linearGradient>
          <linearGradient id="fw-streak" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" style={{ stopColor: "var(--accent-bright)" }} stopOpacity="0" />
            <stop offset="0.5" style={{ stopColor: "var(--accent-hover)" }} stopOpacity="0.4" />
            <stop offset="1" style={{ stopColor: "var(--accent-hover)" }} stopOpacity="0" />
          </linearGradient>
        </defs>
        <rect width="236" height="520" fill="url(#fw-glow)" />
        {/* Sheets lifting out of the bottom-start corner. */}
        <polygon points="0,520 0,392 236,72 236,170" fill="url(#fw-a)" />
        <polygon points="0,520 0,464 236,158 236,232" fill="url(#fw-b)" />
        <polygon points="58,520 236,282 236,346 132,520" fill="url(#fw-a)" opacity="0.65" />
        <polygon points="0,336 236,20 236,26 0,342" fill="url(#fw-streak)" opacity="0.55" />
      </svg>
    </div>
  );
}
