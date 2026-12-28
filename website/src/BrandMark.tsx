import { useId } from "react";

/**
 * Zylra tile mark from `brand/zylra-icon.svg` / `docs/zylra-logo.svg`: the
 * folded teal Z and coral download arrow on the studio tile. Geometry matches
 * the source file exactly (tile 16,16 480x480 rx 112; paths M108 116H376L144
 * 360L250 188Z, M372 156L246 330L340 394H144Z, M372 250V332H408L358 394L308
 * 334H344V286Z). Gradient ids are scoped with useId so header and footer can
 * render the mark side by side without id collisions.
 */
export function BrandMark({
  size = 34,
  className,
  title = "Zylra",
}: {
  size?: number;
  className?: string;
  title?: string | null;
}) {
  const raw = useId();
  const id = raw.replace(/[:]/g, "");
  const tile = `zl-tile-${id}`;
  const glow = `zl-glow-${id}`;
  const edge = `zl-edge-${id}`;
  const upper = `zl-upper-${id}`;
  const lower = `zl-lower-${id}`;
  const arrow = `zl-arrow-${id}`;

  return (
    <svg
      className={className || undefined}
      viewBox="0 0 512 512"
      width={size}
      height={size}
      role={title ? "img" : undefined}
      aria-label={title ?? undefined}
      aria-hidden={title ? undefined : true}
    >
      <defs>
        <linearGradient id={tile} x1="60" y1="24" x2="452" y2="496" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#123A4A" />
          <stop offset="0.55" stopColor="#0B1F2A" />
          <stop offset="1" stopColor="#081822" />
        </linearGradient>
        <radialGradient id={glow} cx="0.78" cy="0.08" r="0.82">
          <stop offset="0" stopColor="#36C1E5" stopOpacity="0.30" />
          <stop offset="0.55" stopColor="#36C1E5" stopOpacity="0.06" />
          <stop offset="1" stopColor="#36C1E5" stopOpacity="0" />
        </radialGradient>
        <linearGradient id={edge} x1="256" y1="16" x2="256" y2="496" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#FFFFFF" stopOpacity="0.22" />
          <stop offset="0.4" stopColor="#FFFFFF" stopOpacity="0.05" />
          <stop offset="1" stopColor="#FFFFFF" stopOpacity="0.015" />
        </linearGradient>
        <linearGradient id={upper} x1="368" y1="116" x2="150" y2="352" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#63D4F1" />
          <stop offset="0.55" stopColor="#36C1E5" />
          <stop offset="1" stopColor="#0B6E8A" />
        </linearGradient>
        <linearGradient id={lower} x1="150" y1="394" x2="360" y2="170" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#99E2F6" />
          <stop offset="0.55" stopColor="#36C1E5" />
          <stop offset="1" stopColor="#0B6E8A" />
        </linearGradient>
        <linearGradient id={arrow} x1="358" y1="250" x2="358" y2="394" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#F8A28D" />
          <stop offset="0.55" stopColor="#F28B72" />
          <stop offset="1" stopColor="#D9684F" />
        </linearGradient>
      </defs>
      <rect x="16" y="16" width="480" height="480" rx="112" fill={`url(#${tile})`} />
      <rect x="16" y="16" width="480" height="480" rx="112" fill={`url(#${glow})`} />
      <rect x="17" y="17" width="478" height="478" rx="111" fill="none" stroke={`url(#${edge})`} strokeWidth="2" />
      <path d="M108 116H376L144 360L250 188Z" fill={`url(#${upper})`} />
      <path d="M372 156L246 330L340 394H144Z" fill={`url(#${lower})`} />
      <path d="M372 250V332H408L358 394L308 334H344V286Z" fill={`url(#${arrow})`} />
    </svg>
  );
}
