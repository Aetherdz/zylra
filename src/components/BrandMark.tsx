import { useId } from "react";

/**
 * Zylra's ribbon mark: the folded teal Z with the coral download arrow whose
 * shaft is cut diagonally at the top (docs/zylra-logo.svg). Geometry lives in
 * the 512-unit tile space and is mapped onto the 80x72 sidebar grid.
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
  const arrow = `zl-arrow-${id}`;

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
        <linearGradient id={upper} x1="368" y1="116" x2="150" y2="352" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#63C6D6" />
          <stop offset="0.55" stopColor="#3FA7B8" />
          <stop offset="1" stopColor="#1B6B80" />
        </linearGradient>
        <linearGradient id={lower} x1="150" y1="394" x2="360" y2="170" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#93DDE8" />
          <stop offset="0.55" stopColor="#3FA7B8" />
          <stop offset="1" stopColor="#1B6B80" />
        </linearGradient>
        <linearGradient id={arrow} x1="358" y1="250" x2="358" y2="394" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#F8A28D" />
          <stop offset="0.55" stopColor="#F28B72" />
          <stop offset="1" stopColor="#D9684F" />
        </linearGradient>
      </defs>
      <g transform="translate(-26.82 -30.043) scale(0.258993)">
        <path d="M108 116H376L144 360L250 188Z" fill={`url(#${upper})`} />
        <path d="M372 156L246 330L340 394H144Z" fill={`url(#${lower})`} />
        <path d="M372 250V332H408L358 394L308 334H344V286Z" fill={`url(#${arrow})`} />
      </g>
    </svg>
  );
}
