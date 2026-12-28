/* Small shared presentational helpers used by both the landing page and
   the Windows help article. Kept in one module so neither page imports the
   other. */

export function DownloadGlyph({ size = 15 }: { size?: number }) {
  return (
    <svg viewBox="0 0 24 24" width={size} height={size} fill="none" stroke="currentColor" strokeWidth="1.7" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M12 3.8v10.4" />
      <path d="m7.8 10.4 4.2 4.2 4.2-4.2" />
      <path d="M4.8 18.4h14.4" />
    </svg>
  );
}

export function ArrowGlyph() {
  return (
    <svg className="arrow" viewBox="0 0 16 16" width="14" height="14" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M3 8h9.5" />
      <path d="m9.2 4.2 4 3.8-4 3.8" />
    </svg>
  );
}

export type GlyphName =
  | "bolt"
  | "queue"
  | "resume"
  | "lock"
  | "shield"
  | "window"
  | "cursor"
  | "grid"
  | "puzzle"
  | "terminal"
  | "download"
  | "sparkles"
  | "heart"
  | "check";

export function Glyph({ name, size = 16 }: { name: GlyphName; size?: number }) {
  const common = {
    className: "glyph",
    width: size,
    height: size,
    viewBox: "0 0 24 24",
    fill: "none",
    stroke: "currentColor",
    strokeWidth: 1.7,
    strokeLinecap: "round" as const,
    strokeLinejoin: "round" as const,
    "aria-hidden": true,
  };
  switch (name) {
    case "bolt":
      return (
        <svg {...common}>
          <path d="M13 2.5 5 13.5h6l-1 8 8-11h-6l1-8Z" />
        </svg>
      );
    case "queue":
      return (
        <svg {...common}>
          <rect x="3.5" y="4" width="17" height="4.5" rx="1.6" />
          <rect x="3.5" y="10" width="17" height="4.5" rx="1.6" />
          <rect x="3.5" y="16" width="11.5" height="4.5" rx="1.6" />
        </svg>
      );
    case "resume":
      return (
        <svg {...common}>
          <path d="M3.5 12a8.5 8.5 0 1 0 2.8-6.3" />
          <path d="M3.5 4.5V9h4.5" />
          <path d="m10.5 9 5 3-5 3V9Z" />
        </svg>
      );
    case "lock":
      return (
        <svg {...common}>
          <rect x="5" y="10.5" width="14" height="10.5" rx="2.2" />
          <path d="M8 10.5V7.5a4 4 0 0 1 8 0v3M12 14.5v2.5" />
        </svg>
      );
    case "shield":
      return (
        <svg {...common}>
          <path d="M12 3.2 5 6v5.4c0 4.3 2.9 7.5 7 9.4 4.1-1.9 7-5.1 7-9.4V6l-7-2.8Z" />
          <path d="m8.8 11.9 2.2 2.2 4.2-4.4" />
        </svg>
      );
    case "window":
      return (
        <svg {...common}>
          <rect x="3" y="4" width="18" height="16" rx="2.6" />
          <path d="M3 9h18M12 12.5v4M9.5 14.5 12 12.5l2.5 2" />
        </svg>
      );
    case "cursor":
      return (
        <svg {...common}>
          <path d="m5 3.5 13.5 6-5.8 1.9-2 5.8L5 3.5Z" />
          <path d="m14 14 5 5" />
        </svg>
      );
    case "grid":
      return (
        <svg {...common}>
          <rect x="4" y="4" width="7" height="7" rx="1.8" />
          <rect x="13" y="4" width="7" height="7" rx="1.8" />
          <rect x="4" y="13" width="7" height="7" rx="1.8" />
          <rect x="13" y="13" width="7" height="7" rx="1.8" />
        </svg>
      );
    case "puzzle":
      return (
        <svg {...common}>
          <path d="M9.5 4a2 2 0 1 1 4 0V5h4.5v4.5h-1a2 2 0 1 0 0 4h1V18H13.5v-1a2 2 0 1 0-4 0v1H5v-4.5h1a2 2 0 1 0 0-4H5V5h4.5V4Z" />
        </svg>
      );
    case "terminal":
      return (
        <svg {...common}>
          <rect x="3" y="4.5" width="18" height="15" rx="2.4" />
          <path d="m7 10 3 2.5L7 15M12.5 15H17" />
        </svg>
      );
    case "download":
      return (
        <svg {...common}>
          <path d="M12 3.5v11" />
          <path d="m7.5 10.5 4.5 4.5 4.5-4.5" />
          <path d="M4.5 19.5h15" />
        </svg>
      );
    case "sparkles":
      return (
        <svg {...common}>
          <path d="M12 3.5 13.7 9l5.3 1.7-5.3 1.7L12 17.5l-1.7-5.1L5 10.7 10.3 9 12 3.5Z" />
          <path d="M19 15.5v4M17 17.5h4" />
        </svg>
      );
    case "heart":
      return (
        <svg {...common}>
          <path d="M12 20s-7.5-4.4-7.5-9.6A4.3 4.3 0 0 1 12 7.7a4.3 4.3 0 0 1 7.5 2.7C19.5 15.6 12 20 12 20Z" />
        </svg>
      );
    case "check":
      return (
        <svg {...common}>
          <circle cx="12" cy="12" r="8.5" />
          <path d="m8.5 12.2 2.4 2.4 4.6-4.8" />
        </svg>
      );
    default:
      return null;
  }
}

export function ShellCommand({ command }: { command: string }) {
  const parts = command.split("/");
  return (
    <code dir="ltr">
      {parts.map((part, index) => (
        <span key={`${index}-${part}`}>
          {index > 0 ? (
            <>
              /<wbr />
            </>
          ) : null}
          {part}
        </span>
      ))}
    </code>
  );
}
