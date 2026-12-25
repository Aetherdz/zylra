/**
 * Background waves: translucent diagonal sheets across the top-end of the main
 * plane and the bottom-start of the sidebar, plus a thin lit streak and faint
 * ripple rings. Pure decoration — hidden from assistive tech, no pointer
 * events, and the CSS opacity follows --wave-opacity (dimmer in dark).
 */
export function AppWaves() {
  return (
    <div className="app-waves" aria-hidden="true">
      <svg viewBox="0 0 900 340" preserveAspectRatio="xMaxYMin slice" focusable="false">
        <defs>
          <linearGradient id="zl-top-glow" x1="1" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="#3FA7B8" stopOpacity="0.1" />
            <stop offset="0.55" stopColor="#3FA7B8" stopOpacity="0.025" />
            <stop offset="1" stopColor="#3FA7B8" stopOpacity="0" />
          </linearGradient>
          <linearGradient id="zl-top-a" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#1B6B80" stopOpacity="0" />
            <stop offset="0.5" stopColor="#1B6B80" stopOpacity="0.09" />
            <stop offset="0.86" stopColor="#3FA7B8" stopOpacity="0.12" />
            <stop offset="1" stopColor="#3FA7B8" stopOpacity="0.02" />
          </linearGradient>
          <linearGradient id="zl-top-b" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#1B6B80" stopOpacity="0" />
            <stop offset="0.42" stopColor="#1B6B80" stopOpacity="0.13" />
            <stop offset="0.82" stopColor="#3FA7B8" stopOpacity="0.17" />
            <stop offset="1" stopColor="#3FA7B8" stopOpacity="0.03" />
          </linearGradient>
          <linearGradient id="zl-top-c" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#3FA7B8" stopOpacity="0" />
            <stop offset="0.5" stopColor="#3FA7B8" stopOpacity="0.08" />
            <stop offset="0.88" stopColor="#63C6D6" stopOpacity="0.1" />
            <stop offset="1" stopColor="#63C6D6" stopOpacity="0.015" />
          </linearGradient>
          <linearGradient id="zl-top-d" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#1B6B80" stopOpacity="0" />
            <stop offset="0.55" stopColor="#3FA7B8" stopOpacity="0.13" />
            <stop offset="1" stopColor="#63C6D6" stopOpacity="0.025" />
          </linearGradient>
          <linearGradient id="zl-top-streak" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#63C6D6" stopOpacity="0" />
            <stop offset="0.5" stopColor="#93DDE8" stopOpacity="0.24" />
            <stop offset="1" stopColor="#93DDE8" stopOpacity="0" />
          </linearGradient>
        </defs>
        <rect width="900" height="340" fill="url(#zl-top-glow)" />
        {/* Diagonal sheets rising from lower-left to upper-right. */}
        <polygon points="20,340 285,0 415,0 150,340" fill="url(#zl-top-a)" />
        <polygon points="200,340 465,0 625,0 360,340" fill="url(#zl-top-b)" />
        <polygon points="430,340 695,0 865,0 600,340" fill="url(#zl-top-c)" />
        <polygon points="700,340 900,83 900,263 840,340" fill="url(#zl-top-d)" opacity="0.7" />
        {/* Thin lit streak + faint ripple rings in the top corner. */}
        <polygon points="300,340 570,0 578,0 308,340" fill="url(#zl-top-streak)" />
        <g fill="none" stroke="#63C6D6" strokeWidth="1">
          <circle cx="742" cy="52" r="86" opacity="0.05" />
          <circle cx="742" cy="52" r="132" opacity="0.035" />
          <circle cx="742" cy="52" r="184" opacity="0.025" />
          <circle cx="742" cy="52" r="244" opacity="0.018" />
        </g>
      </svg>
    </div>
  );
}

export function SidebarWaves() {
  return (
    <div className="sidebar-waves" aria-hidden="true">
      <svg viewBox="0 0 236 520" preserveAspectRatio="xMinYMax slice" focusable="false">
        <defs>
          <linearGradient id="zl-side-glow" x1="0" y1="1" x2="0.7" y2="0">
            <stop offset="0" stopColor="#3FA7B8" stopOpacity="0.09" />
            <stop offset="0.6" stopColor="#3FA7B8" stopOpacity="0.025" />
            <stop offset="1" stopColor="#3FA7B8" stopOpacity="0" />
          </linearGradient>
          <linearGradient id="zl-side-a" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#1B6B80" stopOpacity="0.035" />
            <stop offset="0.5" stopColor="#1B6B80" stopOpacity="0.12" />
            <stop offset="1" stopColor="#3FA7B8" stopOpacity="0.18" />
          </linearGradient>
          <linearGradient id="zl-side-b" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#3FA7B8" stopOpacity="0.03" />
            <stop offset="0.55" stopColor="#3FA7B8" stopOpacity="0.11" />
            <stop offset="1" stopColor="#63C6D6" stopOpacity="0.15" />
          </linearGradient>
          <linearGradient id="zl-side-streak" x1="0" y1="1" x2="1" y2="0">
            <stop offset="0" stopColor="#63C6D6" stopOpacity="0" />
            <stop offset="0.5" stopColor="#93DDE8" stopOpacity="0.2" />
            <stop offset="1" stopColor="#93DDE8" stopOpacity="0" />
          </linearGradient>
        </defs>
        <rect width="236" height="520" fill="url(#zl-side-glow)" />
        {/* Sheets lifting out of the bottom-start corner. */}
        <polygon points="0,520 0,392 236,72 236,170" fill="url(#zl-side-a)" />
        <polygon points="0,520 0,464 236,158 236,232" fill="url(#zl-side-b)" />
        <polygon points="58,520 236,282 236,346 132,520" fill="url(#zl-side-a)" opacity="0.65" />
        <polygon points="0,336 236,20 236,26 0,342" fill="url(#zl-side-streak)" opacity="0.55" />
      </svg>
    </div>
  );
}
