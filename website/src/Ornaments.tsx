/**
 * Ornament system for the opening hero: a symmetrical arabesque rule and a
 * faint girih (eight-point star) field. Kept out of the rest of the site.
 * All motifs are decorative, take their colour from currentColor or the active
 * palette tokens, and stay hidden from assistive tech.
 */

/** Mirror a half of the vine scroll: 320 - x, keeping y. */
const HALF_SCROLL = (
  <g stroke="currentColor" strokeWidth="1.1" strokeLinecap="round" fill="none">
    <path d="M112 14c-9 0-12-7-21-7-7 0-10 5-6 8 4 2.5 9-1 7-5" opacity="0.85" />
    <path d="M93 7c-2-6-9-7-12-3" opacity="0.7" />
    <path d="M122 14c-5-5-10-7-16-7" opacity="0.5" />
    <path d="M108 14H34" opacity="0.4" />
  </g>
);

export function ArabesqueRule({ className }: { className?: string }) {
  return (
    <svg
      className={className ? `arabesque-rule ${className}` : "arabesque-rule"}
      viewBox="0 0 320 28"
      fill="none"
      aria-hidden="true"
      focusable="false"
    >
      {HALF_SCROLL}
      <g transform="translate(320 0) scale(-1 1)">{HALF_SCROLL}</g>
      <g fill="currentColor">
        <path d="M10 14l4-4 4 4-4 4zM302 14l4-4 4 4-4 4z" opacity="0.6" />
      </g>
      <g transform="translate(160 14)">
        <circle r="13" stroke="currentColor" strokeWidth="0.9" opacity="0.35" />
        <rect
          x="-8.5"
          y="-8.5"
          width="17"
          height="17"
          rx="2"
          stroke="currentColor"
          strokeWidth="1.2"
        />
        <rect
          x="-8.5"
          y="-8.5"
          width="17"
          height="17"
          rx="2"
          stroke="currentColor"
          strokeWidth="1.2"
          transform="rotate(45)"
        />
        <circle r="2.3" fill="currentColor" />
      </g>
    </svg>
  );
}

/** Faint girih (eight-point star lattice) washed across the hero and footer. */
export function GirihField({ className }: { className?: string }) {
  return (
    <svg
      className={className ? `girih-field ${className}` : "girih-field"}
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <pattern id="zl-girih" width="96" height="96" patternUnits="userSpaceOnUse">
          <g fill="none" stroke="currentColor" strokeWidth="1">
            <rect x="26" y="26" width="44" height="44" rx="2" opacity="0.8" />
            <rect
              x="26"
              y="26"
              width="44"
              height="44"
              rx="2"
              transform="rotate(45 48 48)"
              opacity="0.8"
            />
            <circle cx="48" cy="48" r="5" opacity="0.7" />
            <path d="M48 0v22M48 74v22M0 48h22M74 48h22" opacity="0.45" />
            <path d="M6 6l14 14M90 6L76 20M6 90l14-14M90 90L76 76" opacity="0.4" />
            <path
              d="M48 72l7 7-7 7-7-7zM48 10l7 7-7 7-7-7zM10 48l7-7 7 7-7 7zM90 48l7-7 7 7-7 7z"
              opacity="0.55"
            />
          </g>
        </pattern>
      </defs>
      <rect width="100%" height="100%" fill="url(#zl-girih)" />
    </svg>
  );
}
