/**
 * Zylra's application mark: two flat amber ribbons fold into the Z, and the
 * lower ribbon opens into a download arrow. Rendered inline so it stays crisp
 * at any size.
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
      <rect x="16" y="16" width="480" height="480" rx="112" fill="#1c0d02" />
      <path d="M108 116H376L144 360L250 188Z" fill="#e6732c" />
      <path d="M372 156L246 330L340 394H144Z" fill="#ffb86b" />
      <path d="M372 250V332H408L358 394L308 334H344V286Z" fill="#ff9a3d" />
    </svg>
  );
}
