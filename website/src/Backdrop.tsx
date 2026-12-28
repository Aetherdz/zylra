import { useId } from "react";

/**
 * Broad, soft cyan bands behind the hero and footer. Purely decorative: the
 * shapes sit at low opacity so the ink stays the focus, and they follow the
 * active theme through CSS custom properties on `.hero-waves` / `.footer-waves`.
 */
export function HeroWaves() {
  const raw = useId();
  const id = raw.replace(/[:]/g, "");
  const band = `zw-band-${id}`;
  const soft = `zw-soft-${id}`;

  return (
    <svg
      className="hero-waves"
      viewBox="0 0 1440 900"
      preserveAspectRatio="xMidYMid slice"
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <linearGradient id={band} x1="0.72" y1="0" x2="0.28" y2="0.82">
          <stop offset="0" stopColor="var(--wave-a)" />
          <stop offset="0.55" stopColor="var(--wave-b)" />
          <stop offset="1" stopColor="var(--wave-c)" />
        </linearGradient>
        <linearGradient id={soft} x1="0" y1="0" x2="0.6" y2="1">
          <stop offset="0" stopColor="var(--wave-d)" />
          <stop offset="1" stopColor="var(--wave-c)" />
        </linearGradient>
      </defs>
      <path
        d="M600 0C760 250 1010 436 1440 548V0Z"
        fill={`url(#${band})`}
      />
      <path
        d="M880 0C1010 176 1190 322 1440 408V0Z"
        fill={`url(#${soft})`}
      />
      <path
        d="M520 0C680 196 880 340 1140 422C1250 456 1350 478 1440 490V520C1230 512 1050 474 880 400C720 330 590 206 492 64Z"
        fill="var(--wave-arc)"
      />
      <path
        d="M0 760C230 690 430 780 700 820C980 862 1210 800 1440 720V900H0Z"
        fill={`url(#${soft})`}
      />
      <path
        d="M0 830C260 770 520 868 820 858C1080 850 1280 792 1440 830V900H0Z"
        fill="var(--wave-e)"
      />
    </svg>
  );
}

export function FooterWaves() {
  const raw = useId();
  const id = raw.replace(/[:]/g, "");
  const band = `zf-band-${id}`;

  return (
    <svg
      className="footer-waves"
      viewBox="0 0 1440 420"
      preserveAspectRatio="none"
      aria-hidden="true"
      focusable="false"
    >
      <defs>
        <linearGradient id={band} x1="0" y1="0" x2="1" y2="1">
          <stop offset="0" stopColor="var(--wave-d)" />
          <stop offset="1" stopColor="var(--wave-c)" />
        </linearGradient>
      </defs>
      <path
        d="M0 230C260 150 520 268 860 208C1100 166 1280 102 1440 70V420H0Z"
        fill={`url(#${band})`}
      />
      <path
        d="M0 310C300 238 560 330 900 282C1140 248 1310 208 1440 226V420H0Z"
        fill="var(--wave-e)"
      />
      <path
        d="M0 372C280 320 600 388 940 360C1180 340 1330 318 1440 334V420H0Z"
        fill="var(--wave-arc)"
      />
    </svg>
  );
}
