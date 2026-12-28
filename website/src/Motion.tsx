import {
  useCallback,
  useEffect,
  useRef,
  useState,
  type HTMLAttributes,
  type PointerEvent as ReactPointerEvent,
  type ReactNode,
} from "react";

/* Hover spotlight: writes the pointer position to CSS variables so the card
   border and background can light up under the cursor. */
export function SpotlightCard({
  className = "",
  children,
  onPointerMove,
  onPointerLeave,
  ...rest
}: HTMLAttributes<HTMLDivElement>) {
  const ref = useRef<HTMLDivElement>(null);

  const move = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      onPointerMove?.(event);
      if (event.pointerType === "touch") return;
      const node = ref.current;
      if (!node) return;
      const rect = node.getBoundingClientRect();
      node.style.setProperty("--spotlight-x", `${event.clientX - rect.left}px`);
      node.style.setProperty("--spotlight-y", `${event.clientY - rect.top}px`);
      node.dataset.spotlight = "on";
    },
    [onPointerMove],
  );

  const leave = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      onPointerLeave?.(event);
      const node = ref.current;
      if (node) node.dataset.spotlight = "off";
    },
    [onPointerLeave],
  );

  return (
    <div
      ref={ref}
      className={`spotlight-card${className ? ` ${className}` : ""}`}
      onPointerMove={move}
      onPointerLeave={leave}
      {...rest}
    >
      {children}
    </div>
  );
}

/* Subtle 3D tilt on pointer move, used on the app preview frames. */
export function TiltedPreview({
  children,
  className = "",
  baseRotateY = -5,
  baseRotateX = 2,
  perspective = 1200,
}: {
  children: ReactNode;
  className?: string;
  baseRotateY?: number;
  baseRotateX?: number;
  perspective?: number;
}) {
  const ref = useRef<HTMLDivElement>(null);
  const reduces = useRef(false);

  useEffect(() => {
    const node = ref.current;
    if (!node) return;
    reduces.current =
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    node.style.transform = reduces.current
      ? "none"
      : `perspective(${perspective}px) rotateY(${baseRotateY}deg) rotateX(${baseRotateX}deg)`;
  }, [baseRotateY, baseRotateX, perspective]);

  const move = useCallback(
    (event: ReactPointerEvent<HTMLDivElement>) => {
      if (event.pointerType === "touch" || reduces.current) return;
      const node = ref.current;
      if (!node) return;
      const rect = node.getBoundingClientRect();
      const relX = (event.clientX - rect.left) / rect.width - 0.5;
      const relY = (event.clientY - rect.top) / rect.height - 0.5;
      const ry = baseRotateY + relX * 8;
      const rx = baseRotateX - relY * 6;
      node.style.transform = `perspective(${perspective}px) rotateY(${ry}deg) rotateX(${rx}deg)`;
    },
    [baseRotateX, baseRotateY, perspective],
  );

  const leave = useCallback(() => {
    const node = ref.current;
    if (!node) return;
    node.style.transform = reduces.current
      ? "none"
      : `perspective(${perspective}px) rotateY(${baseRotateY}deg) rotateX(${baseRotateX}deg)`;
  }, [baseRotateX, baseRotateY]);

  return (
    <div
      ref={ref}
      className={`tilt${className ? ` ${className}` : ""}`}
      onPointerMove={move}
      onPointerLeave={leave}
    >
      {children}
    </div>
  );
}

/* Counts up to a value once the element scrolls into view. */
export function CountUp({
  to,
  duration = 900,
}: {
  to: number;
  duration?: number;
}) {
  const [value, setValue] = useState(0);
  const ref = useRef<HTMLSpanElement>(null);
  const started = useRef(false);

  useEffect(() => {
    const node = ref.current;
    if (!node) return;
    const reduce =
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    if (reduce || !("IntersectionObserver" in window)) {
      started.current = true;
      setValue(to);
      return;
    }
    const observer = new IntersectionObserver(
      (entries) => {
        for (const entry of entries) {
          if (!entry.isIntersecting || started.current) continue;
          started.current = true;
          const start = performance.now();
          const tick = (now: number) => {
            const t = Math.min(1, (now - start) / duration);
            const eased = 1 - Math.pow(1 - t, 3);
            setValue(Math.round(to * eased));
            if (t < 1) requestAnimationFrame(tick);
          };
          requestAnimationFrame(tick);
          observer.disconnect();
        }
      },
      { threshold: 0.5 },
    );
    observer.observe(node);
    return () => observer.disconnect();
  }, [to, duration]);

  return <span ref={ref}>{value}</span>;
}

/* Hero app window: a soft 3D tilt that eases toward the pointer with a lerp
   loop. The rest pose leans like the reference mockups; moving the pointer
   over the hero adds rotateX/rotateY, a small translate/scale and shifts the
   cyan glow behind the window. Disabled for touch input and when the visitor
   asks for reduced motion. */
export function HeroTiltWindow({
  children,
  className = "",
}: {
  children: ReactNode;
  className?: string;
}) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const winRef = useRef<HTMLDivElement>(null);
  const frame = useRef<number | null>(null);
  const target = useRef({ rx: 2.2, ry: -8, rz: -0.6, tx: 0, ty: 0, scale: 1, gx: 0, gy: 0 });
  const current = useRef({ ...target.current });
  const active = useRef(false);
  const enabled = useRef(false);

  useEffect(() => {
    const wrap = wrapRef.current;
    const win = winRef.current;
    if (!wrap || !win) return;

    const reduceQuery = window.matchMedia?.("(prefers-reduced-motion: reduce)");
    const fineQuery = window.matchMedia?.("(hover: hover) and (pointer: fine)");
    const apply = () => {
      const c = current.current;
      win.style.transform = `rotateX(${c.rx.toFixed(3)}deg) rotateY(${c.ry.toFixed(3)}deg) rotateZ(${c.rz.toFixed(3)}deg) translate3d(${c.tx.toFixed(2)}px, ${c.ty.toFixed(2)}px, 0) scale(${c.scale.toFixed(4)})`;
      wrap.style.setProperty("--glow-x", c.gx.toFixed(3));
      wrap.style.setProperty("--glow-y", c.gy.toFixed(3));
    };
    const tick = () => {
      frame.current = null;
      const c = current.current;
      const t = target.current;
      let settled = true;
      for (const key of ["rx", "ry", "rz", "tx", "ty", "scale", "gx", "gy"] as const) {
        const delta = t[key] - c[key];
        if (Math.abs(delta) > 0.0005) settled = false;
        c[key] += delta * 0.12;
      }
      apply();
      if (!settled) {
        frame.current = requestAnimationFrame(tick);
      }
    };
    const kick = () => {
      if (frame.current === null) frame.current = requestAnimationFrame(tick);
    };
    const reset = () => {
      const t = target.current;
      t.rx = 2.2;
      t.ry = -8;
      t.rz = -0.6;
      t.tx = 0;
      t.ty = 0;
      t.scale = 1;
      t.gx = 0;
      t.gy = 0;
      active.current = false;
      kick();
    };
    const onMove = (event: PointerEvent) => {
      if (!enabled.current || event.pointerType === "touch") return;
      const rect = wrap.getBoundingClientRect();
      if (!rect.width || !rect.height) return;
      const nx = Math.max(-1.25, Math.min(1.25, (event.clientX - rect.left) / rect.width - 0.5) * 2);
      const ny = Math.max(-1.25, Math.min(1.25, (event.clientY - rect.top) / rect.height - 0.5) * 2);
      const t = target.current;
      t.rx = 2.2 - ny * 4.5;
      t.ry = -8 + nx * 7;
      t.rz = -0.6 + nx * 0.8;
      t.tx = nx * 10;
      t.ty = ny * 7;
      t.scale = 1.015;
      t.gx = nx;
      t.gy = ny;
      kick();
    };
    const host = (wrap.closest(".hero") as HTMLElement | null) ?? wrap;
    const sync = () => {
      const can = !reduceQuery?.matches && fineQuery?.matches !== false;
      enabled.current = can;
      if (frame.current !== null) {
        cancelAnimationFrame(frame.current);
        frame.current = null;
      }
      host.removeEventListener("pointermove", onMove);
      host.removeEventListener("pointerleave", reset);
      if (can) {
        host.addEventListener("pointermove", onMove);
        host.addEventListener("pointerleave", reset);
        apply();
        kick();
      } else {
        // Keep the static rest pose from CSS, no inline transform.
        win.style.transform = "";
        wrap.style.removeProperty("--glow-x");
        wrap.style.removeProperty("--glow-y");
      }
    };
    sync();
    reduceQuery?.addEventListener?.("change", sync);
    fineQuery?.addEventListener?.("change", sync);
    return () => {
      reduceQuery?.removeEventListener?.("change", sync);
      fineQuery?.removeEventListener?.("change", sync);
      host.removeEventListener("pointermove", onMove);
      host.removeEventListener("pointerleave", reset);
      if (frame.current !== null) cancelAnimationFrame(frame.current);
    };
  }, []);

  return (
    <div ref={wrapRef} dir="ltr" className={`hero-app${className ? ` ${className}` : ""}`}>
      <div className="hero-app-stage">
        <div ref={winRef} className="app-window">
          {children}
        </div>
      </div>
    </div>
  );
}
