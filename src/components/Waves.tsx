/**
 * Background ribbons: two translucent diagonal sheets behind the topbar
 * (one fading in toward a hard right edge, one hard on both edges and fading
 * across) and two parallel sheets in the sidebar. Pure decoration — hidden
 * from assistive tech, no pointer events, and the CSS opacity follows
 * --wave-opacity (dimmer in dark).
 */
export function AppWaves() {
  return (
    <div className="app-waves" aria-hidden="true">
      <svg
        viewBox="0 0 1291 180"
        preserveAspectRatio="xMaxYMin meet"
        focusable="false"
      >
        <defs>
          <linearGradient
            id="zl-main-a"
            gradientUnits="userSpaceOnUse"
            x1="285"
            y1="0"
            x2="542"
            y2="0"
          >
            <stop offset="0" stopColor="#36C1E5" stopOpacity="0" />
            <stop offset="0.15" stopColor="#36C1E5" stopOpacity="0.04" />
            <stop offset="0.5" stopColor="#36C1E5" stopOpacity="0.09" />
            <stop offset="0.8" stopColor="#36C1E5" stopOpacity="0.17" />
            <stop offset="1" stopColor="#63D4F1" stopOpacity="0.24" />
          </linearGradient>
          <linearGradient
            id="zl-main-b"
            gradientUnits="userSpaceOnUse"
            x1="592"
            y1="0"
            x2="755"
            y2="0"
          >
            <stop offset="0" stopColor="#63D4F1" stopOpacity="0.34" />
            <stop offset="0.45" stopColor="#36C1E5" stopOpacity="0.24" />
            <stop offset="1" stopColor="#36C1E5" stopOpacity="0.13" />
          </linearGradient>
          <linearGradient
            id="zl-main-veil"
            gradientUnits="userSpaceOnUse"
            x1="0"
            y1="0"
            x2="0"
            y2="180"
          >
            <stop offset="0" stopColor="#ffffff" stopOpacity="1" />
            <stop offset="0.5" stopColor="#ffffff" stopOpacity="0.82" />
            <stop offset="0.8" stopColor="#ffffff" stopOpacity="0.62" />
            <stop offset="1" stopColor="#ffffff" stopOpacity="0.45" />
          </linearGradient>
          <mask
            id="zl-main-mask"
            maskUnits="userSpaceOnUse"
            x="0"
            y="0"
            width="1291"
            height="180"
          >
            <rect
              x="0"
              y="0"
              width="1291"
              height="180"
              fill="url(#zl-main-veil)"
            />
          </mask>
        </defs>
        <g mask="url(#zl-main-mask)">
          {/* Fade in from the left, hard diagonal right edge. */}
          <polygon
            points="285,0 542,0 367.6,180 110.6,180"
            fill="url(#zl-main-a)"
          />
          {/* Hard left edge, gentle falloff, hard right edge. */}
          <polygon
            points="592,0 755,0 580.6,180 417.6,180"
            fill="url(#zl-main-b)"
          />
        </g>
      </svg>
    </div>
  );
}

export function SidebarWaves() {
  return (
    <div className="sidebar-waves" aria-hidden="true">
      <svg
        viewBox="0 0 245 1024"
        preserveAspectRatio="xMinYMid slice"
        focusable="false"
      >
        <defs>
          <linearGradient
            id="zl-side-diag"
            gradientUnits="userSpaceOnUse"
            x1="0"
            y1="0"
            x2="708"
            y2="708"
          >
            <stop offset="0.3" stopColor="#36C1E5" stopOpacity="0" />
            <stop offset="0.36" stopColor="#36C1E5" stopOpacity="0.03" />
            <stop offset="0.42" stopColor="#36C1E5" stopOpacity="0.1" />
            <stop offset="0.46" stopColor="#36C1E5" stopOpacity="0.17" />
            <stop offset="0.5" stopColor="#63D4F1" stopOpacity="0.23" />
            <stop offset="1" stopColor="#63D4F1" stopOpacity="0.23" />
          </linearGradient>
          <linearGradient
            id="zl-side-veil"
            gradientUnits="userSpaceOnUse"
            x1="0"
            y1="390"
            x2="0"
            y2="700"
          >
            <stop offset="0" stopColor="#ffffff" stopOpacity="0" />
            <stop offset="0.14" stopColor="#ffffff" stopOpacity="0.35" />
            <stop offset="0.26" stopColor="#ffffff" stopOpacity="0.62" />
            <stop offset="0.5" stopColor="#ffffff" stopOpacity="1" />
            <stop offset="0.72" stopColor="#ffffff" stopOpacity="0.62" />
            <stop offset="0.88" stopColor="#ffffff" stopOpacity="0.28" />
            <stop offset="1" stopColor="#ffffff" stopOpacity="0" />
          </linearGradient>
          <mask
            id="zl-side-mask"
            maskUnits="userSpaceOnUse"
            x="0"
            y="390"
            width="245"
            height="320"
          >
            <rect
              x="0"
              y="390"
              width="245"
              height="320"
              fill="url(#zl-side-veil)"
            />
          </mask>
          <clipPath id="zl-side-clip">
            <polygon points="0,390 245,390 245,463 0,708" />
          </clipPath>
          <linearGradient
            id="zl-side-diag-b"
            gradientUnits="userSpaceOnUse"
            x1="0"
            y1="0"
            x2="840"
            y2="840"
          >
            <stop offset="0.4643" stopColor="#36C1E5" stopOpacity="0" />
            <stop offset="0.474" stopColor="#63D4F1" stopOpacity="0.02" />
            <stop offset="0.484" stopColor="#63D4F1" stopOpacity="0.08" />
            <stop offset="0.492" stopColor="#63D4F1" stopOpacity="0.13" />
            <stop offset="0.5" stopColor="#63D4F1" stopOpacity="0.13" />
          </linearGradient>
          <linearGradient
            id="zl-side-veil-b"
            gradientUnits="userSpaceOnUse"
            x1="0"
            y1="550"
            x2="0"
            y2="710"
          >
            <stop offset="0" stopColor="#ffffff" stopOpacity="0" />
            <stop offset="0.3" stopColor="#ffffff" stopOpacity="0.55" />
            <stop offset="0.5" stopColor="#ffffff" stopOpacity="1" />
            <stop offset="0.8" stopColor="#ffffff" stopOpacity="0.6" />
            <stop offset="1" stopColor="#ffffff" stopOpacity="0.2" />
          </linearGradient>
          <mask
            id="zl-side-mask-b"
            maskUnits="userSpaceOnUse"
            x="0"
            y="530"
            width="245"
            height="180"
          >
            <rect
              x="0"
              y="550"
              width="245"
              height="160"
              fill="url(#zl-side-veil-b)"
            />
          </mask>
          <clipPath id="zl-side-clip-b">
            <polygon points="245,535 245,595 132,708 72,708" />
          </clipPath>
        </defs>
        <g clipPath="url(#zl-side-clip)" mask="url(#zl-side-mask)">
          <rect
            x="0"
            y="390"
            width="245"
            height="330"
            fill="url(#zl-side-diag)"
          />
        </g>
        <g clipPath="url(#zl-side-clip-b)" mask="url(#zl-side-mask-b)">
          <rect
            x="0"
            y="530"
            width="245"
            height="180"
            fill="url(#zl-side-diag-b)"
          />
        </g>
      </svg>
    </div>
  );
}
