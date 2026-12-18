import { useId } from "react";

/**
 * Zylra's application mark: two warm amber ribbons fold into the Z, the lower
 * ribbon opens into a download arrow tinted by the active palette's third
 * accent, and a faint flame sheen sits in the obsidian tile. Rendered inline
 * so it stays crisp at any size.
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
          <stop offset="0" stopColor="#22150c" />
          <stop offset="0.55" stopColor="#0f0905" />
          <stop offset="1" stopColor="#060302" />
        </linearGradient>
        <radialGradient id={glow} cx="0.78" cy="0.08" r="0.82">
          <stop offset="0" stopColor="#ff9a3d" stopOpacity="0.34" />
          <stop offset="0.55" stopColor="#ff9a3d" stopOpacity="0.07" />
          <stop offset="1" stopColor="#ff9a3d" stopOpacity="0" />
        </radialGradient>
        <linearGradient id={edge} x1="256" y1="16" x2="256" y2="496" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#FFFFFF" stopOpacity="0.22" />
          <stop offset="0.4" stopColor="#FFFFFF" stopOpacity="0.05" />
          <stop offset="1" stopColor="#FFFFFF" stopOpacity="0.015" />
        </linearGradient>
        <linearGradient id={upper} x1="368" y1="116" x2="150" y2="352" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#ffb25c" />
          <stop offset="0.55" stopColor="#f97316" />
          <stop offset="1" stopColor="#b83b0a" />
        </linearGradient>
        <linearGradient id={lower} x1="150" y1="394" x2="360" y2="170" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#ffe08a" />
          <stop offset="0.55" stopColor="#ffb340" />
          <stop offset="1" stopColor="#f27a12" />
        </linearGradient>
        <linearGradient id={arrow} x1="358" y1="250" x2="358" y2="394" gradientUnits="userSpaceOnUse">
          <stop offset="0" style={{ stopColor: "var(--accent-3, #2dd4bf)" }} />
          <stop offset="1" style={{ stopColor: "var(--accent-3-strong, #14b8a6)" }} />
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
      <path d="M108 116H376L144 360L250 188Z" fill={`url(#${upper})`} />
      <path d="M372 156L246 330L340 394H144Z" fill={`url(#${lower})`} />
      <path d="M372 250V332H408L358 394L308 334H344V286Z" fill={`url(#${arrow})`} />
    </svg>
  );
}
