import { useId } from "react";

/**
 * Zylra's original release mark: the folded ribbon Z with the tapered download
 * arrow that shipped with the first releases (docs/zylra-logo.svg, v0.2.0).
 * Geometry is kept in the original 512-unit coordinate space and mapped onto
 * the 80x72 sidebar grid; the palette is the studio teal with shaded undersides
 * for the folds.
 */
export function BrandMark({
  size = 80,
  className,
  title = "Zylra",
}: {
  size?: number;
  className?: string;
  title?: string | null;
}) {
  const raw = useId();
  const id = raw.replace(/[:]/g, "");
  const upper = `zl-upper-${id}`;
  const lower = `zl-lower-${id}`;
  const shade = `zl-shade-${id}`;
  const fold = `zl-fold-${id}`;
  const arrow = `zl-arrow-${id}`;
  const clip = `zl-clip-${id}`;

  return (
    <svg
      className={className || undefined}
      viewBox="0 0 80 72"
      width={size}
      height={Math.round((size * 72) / 80)}
      role={title ? "img" : undefined}
      aria-label={title ?? undefined}
      aria-hidden={title ? undefined : true}
    >
      <defs>
        <linearGradient id={upper} x1="72" y1="2" x2="22" y2="52" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#26b1dc" />
          <stop offset="0.35" stopColor="#1aa2d2" />
          <stop offset="0.7" stopColor="#1185b7" />
          <stop offset="1" stopColor="#0c6c99" />
        </linearGradient>
        <linearGradient id={lower} x1="22" y1="64" x2="74" y2="8" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#22aade" />
          <stop offset="0.45" stopColor="#199dd1" />
          <stop offset="0.8" stopColor="#1286b8" />
          <stop offset="1" stopColor="#0f79a8" />
        </linearGradient>
        <linearGradient id={shade} x1="56" y1="16" x2="16" y2="64" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#0a496b" />
          <stop offset="0.5" stopColor="#043a58" />
          <stop offset="1" stopColor="#022b43" />
        </linearGradient>
        <linearGradient id={fold} x1="3" y1="2" x2="28" y2="16" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#0b5578" />
          <stop offset="1" stopColor="#043650" />
        </linearGradient>
        <linearGradient id={arrow} x1="68" y1="34" x2="68" y2="67" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#2ab6e0" />
          <stop offset="0.55" stopColor="#17aad8" />
          <stop offset="1" stopColor="#0f97c8" />
        </linearGradient>
        <clipPath id={clip}>
          <rect x="0" y="36.8" width="80" height="36" />
        </clipPath>
      </defs>

      {/* Shaded underside along the right side of the diagonal ribbon. */}
      <path d="M56 16L55 24L45 38L33 53L14 54V51L42 24Z" fill={`url(#${shade})`} />
      {/* Shaded left end of the bottom bar. */}
      <path d="M2 66.8L10 53H29L20 66.8Z" fill={`url(#${shade})`} />

      {/* Original ribbon geometry: upper ribbon and lower ribbon. */}
      <g transform="translate(-26.84 -27.01) scale(0.262 0.238)">
        <path d="M112 124H372L140 364L254 190Z" fill={`url(#${upper})`} />
        <path d="M396 132L242 326L348 394H142L396 132Z" fill={`url(#${lower})`} />
      </g>

      {/* Original arrow, trimmed to a flat stem top like the studio mark. */}
      <g clipPath={`url(#${clip})`}>
        <g transform="translate(-26.84 -27.01) scale(0.262 0.238)">
          <path
            d="M372 250V334H408L358 394L308 334H344V286L372 250Z"
            fill={`url(#${arrow})`}
          />
        </g>
      </g>
      <path d="M63.28 36.8H70.62V44H63.28Z" fill={`url(#${arrow})`} />

      {/* Folded underside of the top bar at the left. */}
      <path d="M2.5 2.5H7L29 15.6H13Z" fill={`url(#${fold})`} />
      {/* Bottom bar left shade over the ribbon tip. */}
      <path d="M2.5 66.8L10.5 53L23 53.4L16 66.8Z" fill={`url(#${shade})`} />
    </svg>
  );
}
