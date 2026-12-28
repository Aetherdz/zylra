import { useId } from "react";

/**
 * Zylra mark from `brand/zylra-icon.svg`: the brand's Z and coral download
 * arrow on the studio tile. Geometry matches the source file exactly (tile
 * 16,16 480×480 rx 112; mark group translate(54.5,84.1) scale(5.373); paths
 * M4 6H48V16L16 48H48V58H4V47L35 16H4Z, M57 20H64V45H57Z, M50 43H71L60.5 58Z).
 * Gradient ids are scoped with useId so header and footer can render the
 * mark side by side without id collisions.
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
  const z = `zl-z-${id}`;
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
          <stop offset="0" stopColor="#12333F" />
          <stop offset="0.55" stopColor="#0A2029" />
          <stop offset="1" stopColor="#05131B" />
        </linearGradient>
        <radialGradient id={glow} cx="0.78" cy="0.08" r="0.82">
          <stop offset="0" stopColor="#3FA7B8" stopOpacity="0.20" />
          <stop offset="0.55" stopColor="#3FA7B8" stopOpacity="0.05" />
          <stop offset="1" stopColor="#3FA7B8" stopOpacity="0" />
        </radialGradient>
        <linearGradient id={edge} x1="256" y1="16" x2="256" y2="496" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#FFFFFF" stopOpacity="0.18" />
          <stop offset="0.4" stopColor="#FFFFFF" stopOpacity="0.05" />
          <stop offset="1" stopColor="#FFFFFF" stopOpacity="0.015" />
        </linearGradient>
        <linearGradient id={z} x1="6" y1="8" x2="46" y2="58" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#7ADCEA" />
          <stop offset="0.5" stopColor="#3FB0C4" />
          <stop offset="1" stopColor="#1C7B92" />
        </linearGradient>
        <linearGradient id={arrow} x1="60.5" y1="20" x2="60.5" y2="58" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#F8A28D" />
          <stop offset="0.55" stopColor="#F28B72" />
          <stop offset="1" stopColor="#DC6D54" />
        </linearGradient>
      </defs>
      <rect x="16" y="16" width="480" height="480" rx="112" fill={`url(#${tile})`} />
      <rect x="16" y="16" width="480" height="480" rx="112" fill={`url(#${glow})`} />
      <rect
        x="17"
        y="17"
        width="478"
        height="478"
        rx="111"
        fill="none"
        stroke={`url(#${edge})`}
        strokeWidth="2"
      />
      <g transform="translate(54.5 84.1) scale(5.373)">
        <path d="M4 6H48V16L16 48H48V58H4V47L35 16H4Z" fill={`url(#${z})`} />
        <path d="M57 20H64V45H57Z" fill={`url(#${arrow})`} />
        <path d="M50 43H71L60.5 58Z" fill={`url(#${arrow})`} />
      </g>
    </svg>
  );
}

/**
 * The official Zylra ribbon mark used in the desktop app: the folded teal Z
 * with the coral download arrow (src/components/BrandMark.tsx, docs/zylra-logo.svg).
 * Geometry lives in the 512-unit tile space mapped onto the 80x72 grid.
 */
export function ZylraGlyph({
  size = 40,
  className,
  title = null,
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
      focusable="false"
    >
      <defs>
        <linearGradient
          id={upper}
          x1="368"
          y1="116"
          x2="150"
          y2="352"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0" stopColor="#63D4F1" />
          <stop offset="0.55" stopColor="#36C1E5" />
          <stop offset="1" stopColor="#0B6E8A" />
        </linearGradient>
        <linearGradient
          id={lower}
          x1="150"
          y1="394"
          x2="360"
          y2="170"
          gradientUnits="userSpaceOnUse"
        >
          <stop offset="0" stopColor="#99E2F6" />
          <stop offset="0.55" stopColor="#36C1E5" />
          <stop offset="1" stopColor="#0B6E8A" />
        </linearGradient>
        <linearGradient
          id={arrow}
          x1="358"
          y1="250"
          x2="358"
          y2="394"
          gradientUnits="userSpaceOnUse"
        >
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
