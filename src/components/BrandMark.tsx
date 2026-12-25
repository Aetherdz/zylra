import { useId } from "react";

/**
 * Zylra's studio mark: a folded Z with cut top-left and bottom-left facets
 * and a cyan download arrow tucked beside the lower bar, drawn without a tile
 * so it sits directly on the sidebar plane. Traced against the reference logo
 * at 1536x1024 (viewBox 0 0 80 68 maps to x72..152, y40..108).
 */
export function BrandMark({
  size = 38,
  className,
  title = "Zylra",
}: {
  size?: number;
  className?: string;
  title?: string | null;
}) {
  const raw = useId();
  const id = raw.replace(/[:]/g, "");
  const body = `zl-z-${id}`;
  const fold = `zl-fold-${id}`;
  const arrow = `zl-arrow-${id}`;

  return (
    <svg
      className={className || undefined}
      viewBox="0 0 80 68"
      width={size}
      height={size}
      role={title ? "img" : undefined}
      aria-label={title ?? undefined}
      aria-hidden={title ? undefined : true}
    >
      <defs>
        <linearGradient id={body} x1="2" y1="64" x2="72" y2="4" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#0077a3" />
          <stop offset="0.42" stopColor="#118ab8" />
          <stop offset="0.78" stopColor="#1f9fcd" />
          <stop offset="1" stopColor="#2baad5" />
        </linearGradient>
        <linearGradient id={fold} x1="2" y1="2" x2="20" y2="14" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#003a59" />
          <stop offset="1" stopColor="#00658f" />
        </linearGradient>
        <linearGradient id={arrow} x1="66" y1="34" x2="66" y2="67" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#17aadd" />
          <stop offset="1" stopColor="#25b9e6" />
        </linearGradient>
      </defs>
      {/* Top bar, diagonal leg and lower bar share one gradient so their
          overlaps blend into a single folded ribbon. */}
      <g fill={`url(#${body})`}>
        <path d="M0 2H72V14H10Z" />
        <path d="M36 14H64L34 52H10Z" />
        <path d="M20 54H56V66H16Z" />
      </g>
      {/* Dark facets: top-left cut fold and the corner under the diagonal. */}
      <path d="M0 2H4L22 14H10Z" fill={`url(#${fold})`} />
      <path d="M14 56 18 68H0V64Z" fill="#003a5c" />
      <rect x="61.5" y="34" width="9" height="20" rx="2" fill={`url(#${arrow})`} />
      <path
        d="M54 52H78L67.4 65.7a1.8 1.8 0 0 1-2.8 0Z"
        fill={`url(#${arrow})`}
        stroke={`url(#${arrow})`}
        strokeWidth="2"
        strokeLinejoin="round"
      />
    </svg>
  );
}
