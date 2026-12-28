import { useEffect, useRef } from "react";

/* Interactive dot field behind the hero. Dots are pushed away from the
   cursor while it moves, then spring back to their rest position. The
   colours follow the active palette and theme through the CSS tokens. */

interface Dot {
  ax: number;
  ay: number;
  sx: number;
  sy: number;
}

const TWO_PI = Math.PI * 2;

function withAlpha(value: string, alpha: number): string {
  const hex = value.trim();
  if (/^#[0-9a-f]{3}([0-9a-f]{3})?$/i.test(hex)) {
    const full =
      hex.length === 4
        ? `#${hex[1]}${hex[1]}${hex[2]}${hex[2]}${hex[3]}${hex[3]}`
        : hex;
    const n = Number.parseInt(full.slice(1), 16);
    return `rgba(${(n >> 16) & 255}, ${(n >> 8) & 255}, ${n & 255}, ${alpha})`;
  }
  return hex;
}

export default function DotField({ className = "" }: { className?: string }) {
  const wrapRef = useRef<HTMLDivElement>(null);
  const canvasRef = useRef<HTMLCanvasElement>(null);

  useEffect(() => {
    const wrap = wrapRef.current;
    const canvas = canvasRef.current;
    if (!wrap || !canvas) return;
    const ctx = canvas.getContext("2d", { alpha: true });
    if (!ctx) return;
    const host: HTMLDivElement = wrap;
    const el: HTMLCanvasElement = canvas;
    const c2d: CanvasRenderingContext2D = ctx;

    const reduce =
      window.matchMedia?.("(prefers-reduced-motion: reduce)").matches ?? false;
    const dpr = Math.min(window.devicePixelRatio || 1, 2);

    const dotRadius = 1.8;
    const dotSpacing = 17;
    const step = dotRadius + dotSpacing;
    const cursorRadius = 230;
    const bulgeStrength = 48;
    const glowRadius = 150;

    let dots: Dot[] = [];
    let width = 0;
    let height = 0;
    let raf = 0;
    let running = false;
    let visible = true;

    const pointer = { x: -9999, y: -9999, speed: 0, active: false };
    let engagement = 0;

    let gradientFrom = "rgba(10, 11, 11, 0.16)";
    let gradientTo = "rgba(10, 11, 11, 0.05)";
    let glowIn = "rgba(7, 123, 91, 0.1)";
    let glowOut = "rgba(7, 123, 91, 0)";

    function readColors() {
      const style = getComputedStyle(document.documentElement);
      const ink = style.getPropertyValue("--ink").trim() || "#0a0b0b";
      const accent = style.getPropertyValue("--accent").trim() || "#077b5b";
      const dark = document.documentElement.dataset.theme === "dark";
      gradientFrom = withAlpha(ink, dark ? 0.22 : 0.16);
      gradientTo = withAlpha(ink, dark ? 0.07 : 0.05);
      glowIn = withAlpha(accent, dark ? 0.18 : 0.1);
      glowOut = withAlpha(accent, 0);
    }

    function buildDots() {
      if (!width || !height) {
        dots = [];
        return;
      }
      const cols = Math.floor(width / step);
      const rows = Math.floor(height / step);
      const padX = (width % step) / 2;
      const padY = (height % step) / 2;
      const next: Dot[] = [];
      for (let row = 0; row < rows; row++) {
        for (let col = 0; col < cols; col++) {
          const ax = padX + col * step + step / 2;
          const ay = padY + row * step + step / 2;
          next.push({ ax, ay, sx: ax, sy: ay });
        }
      }
      dots = next;
    }

    function draw() {
      if (!ctx || !width || !height) return;
      ctx.clearRect(0, 0, width, height);

      const active = engagement > 0.01;
      if (active) {
        const glow = ctx.createRadialGradient(
          pointer.x,
          pointer.y,
          0,
          pointer.x,
          pointer.y,
          glowRadius,
        );
        glow.addColorStop(0, glowIn);
        glow.addColorStop(1, glowOut);
        ctx.fillStyle = glow;
        ctx.beginPath();
        ctx.arc(pointer.x, pointer.y, glowRadius, 0, TWO_PI);
        ctx.fill();
      }

      const gradient = ctx.createLinearGradient(0, 0, width, height);
      gradient.addColorStop(0, gradientFrom);
      gradient.addColorStop(1, gradientTo);
      ctx.fillStyle = gradient;

      const crSq = cursorRadius * cursorRadius;
      const rad = dotRadius / 2;
      ctx.beginPath();
      for (let i = 0; i < dots.length; i++) {
        const dot = dots[i];
        if (active) {
          const dx = pointer.x - dot.ax;
          const dy = pointer.y - dot.ay;
          const distSq = dx * dx + dy * dy;
          if (distSq < crSq) {
            const dist = Math.sqrt(distSq) || 1;
            const falloff = 1 - dist / cursorRadius;
            const push = falloff * falloff * bulgeStrength * engagement;
            const angle = Math.atan2(dy, dx);
            dot.sx += (dot.ax - Math.cos(angle) * push - dot.sx) * 0.18;
            dot.sy += (dot.ay - Math.sin(angle) * push - dot.sy) * 0.18;
          } else {
            dot.sx += (dot.ax - dot.sx) * 0.12;
            dot.sy += (dot.ay - dot.sy) * 0.12;
          }
        } else if (dot.sx !== dot.ax || dot.sy !== dot.ay) {
          dot.sx = dot.ax;
          dot.sy = dot.ay;
        }
        ctx.moveTo(dot.sx + rad, dot.sy);
        ctx.arc(dot.sx, dot.sy, rad, 0, TWO_PI);
      }
      ctx.fill();
    }

    function stepFrame() {
      raf = 0;
      const target = pointer.active ? Math.min(pointer.speed / 20, 1) : 0;
      engagement += (target - engagement) * 0.08;
      pointer.speed *= 0.86;
      if (engagement < 0.0016) {
        engagement = 0;
        pointer.speed *= 0.5;
      }
      draw();
      if (engagement > 0 || pointer.speed > 0.08) {
        raf = requestAnimationFrame(stepFrame);
      }
    }

    function ensureLoop() {
      if (reduce || !running || !visible || raf) return;
      raf = requestAnimationFrame(stepFrame);
    }

    function resize() {
      const rect = host.getBoundingClientRect();
      width = rect.width;
      height = rect.height;
      if (!width || !height) return;
      el.width = Math.round(width * dpr);
      el.height = Math.round(height * dpr);
      el.style.width = `${width}px`;
      el.style.height = `${height}px`;
      c2d.setTransform(dpr, 0, 0, dpr, 0, 0);
      buildDots();
      if (!raf) draw();
    }

    function onPointerMove(event: PointerEvent) {
      if (reduce || !visible) return;
      const rect = host.getBoundingClientRect();
      const x = event.clientX - rect.left;
      const y = event.clientY - rect.top;
      const inside = x >= 0 && y >= 0 && x <= rect.width && y <= rect.height;
      if (!inside) {
        pointer.active = false;
        pointer.speed = 0;
        ensureLoop();
        return;
      }
      const dx = x - pointer.x;
      const dy = y - pointer.y;
      if (pointer.active) pointer.speed += Math.hypot(dx, dy);
      pointer.x = x;
      pointer.y = y;
      pointer.active = true;
      ensureLoop();
    }

    function onPointerLeave() {
      pointer.active = false;
      pointer.speed = 0;
      ensureLoop();
    }

    readColors();
    resize();
    if (!reduce) draw();

    const resizeObserver =
      "ResizeObserver" in window ? new ResizeObserver(resize) : null;
    resizeObserver?.observe(wrap);
    if (!resizeObserver) window.addEventListener("resize", resize);

    let intersection: IntersectionObserver | null = null;
    if ("IntersectionObserver" in window) {
      intersection = new IntersectionObserver(
        (entries) => {
          for (const entry of entries) {
            visible = entry.isIntersecting;
            if (visible) ensureLoop();
            else if (raf) {
              cancelAnimationFrame(raf);
              raf = 0;
            }
          }
        },
        { threshold: 0 },
      );
      intersection.observe(wrap);
    }

    const colorObserver = new MutationObserver(() => {
      readColors();
      if (!raf) draw();
    });
    colorObserver.observe(document.documentElement, {
      attributes: true,
      attributeFilter: ["data-theme", "data-accent", "lang", "dir"],
    });

    window.addEventListener("pointermove", onPointerMove, { passive: true });
    window.addEventListener("pointerleave", onPointerLeave, { passive: true });
    window.addEventListener("blur", onPointerLeave);
    document.addEventListener("pointerleave", onPointerLeave);

    running = true;
    if (!reduce) ensureLoop();

    return () => {
      running = false;
      if (raf) cancelAnimationFrame(raf);
      resizeObserver?.disconnect();
      if (!resizeObserver) window.removeEventListener("resize", resize);
      intersection?.disconnect();
      colorObserver.disconnect();
      window.removeEventListener("pointermove", onPointerMove);
      window.removeEventListener("pointerleave", onPointerLeave);
      window.removeEventListener("blur", onPointerLeave);
      document.removeEventListener("pointerleave", onPointerLeave);
    };
  }, []);

  return (
    <div ref={wrapRef} className={`dot-field${className ? ` ${className}` : ""}`} aria-hidden="true">
      <canvas ref={canvasRef} />
    </div>
  );
}
