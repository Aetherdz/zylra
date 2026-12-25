import { useId } from "react";

/**
 * Zylra's sidebar mark without a tile: a 10-unit geometric Z on a 64-unit grid
 * whose 45-degree diagonal matches the bar weight, plus a coral download arrow
 * docked beside the lower bar on the same baseline.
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
  const arrow = `zl-arrow-${id}`;

  return (
    <svg
      className={className || undefined}
      viewBox="0 0 75 64"
      width={size}
      height={size}
      role={title ? "img" : undefined}
      aria-label={title ?? undefined}
      aria-hidden={title ? undefined : true}
    >
      <defs>
        <linearGradient id={body} x1="6" y1="8" x2="46" y2="58" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#7adcea" />
          <stop offset="0.5" stopColor="#3fb0c4" />
          <stop offset="1" stopColor="#1c7b92" />
        </linearGradient>
        <linearGradient id={arrow} x1="60.5" y1="20" x2="60.5" y2="58" gradientUnits="userSpaceOnUse">
          <stop offset="0" stopColor="#f8a28d" />
          <stop offset="0.55" stopColor="#f28b72" />
          <stop offset="1" stopColor="#dc6d54" />
        </linearGradient>
      </defs>
      <path d="M4 6H48V16L16 48H48V58H4V47L35 16H4Z" fill={`url(#${body})`} />
      <path d="M57 20H64V45H57Z" fill={`url(#${arrow})`} />
      <path d="M50 43H71L60.5 58Z" fill={`url(#${arrow})`} />
    </svg>
  );
}
