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
