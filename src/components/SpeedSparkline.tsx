import { useEffect, useId, useRef, useState } from "react";
import { formatSpeed } from "../format";
import { smoothPath } from "../curve";

const SAMPLES = 40;
const WIDTH = 190;
const HEIGHT = 62;

function padded(seed: number[] | null | undefined): number[] {
  if (!seed || seed.length === 0) return new Array(SAMPLES).fill(0);
  const tail = seed.slice(-SAMPLES).map((value) => Math.max(0, value));
  return [...new Array(SAMPLES - tail.length).fill(0), ...tail];
}

/**
 * A 1 Hz speed history for the sidebar. It samples on its own timer instead of
 * reacting to every telemetry event, and it stops while the window is hidden so
 * a background download does not keep the webview busy.
 */
export function SpeedSparkline({
  value,
  seed,
  label,
}: {
  value: number;
  seed?: number[] | null;
  label: string;
}) {
  const [series, setSeries] = useState<number[]>(() => padded(seed));
  const latest = useRef(value);
  const seeded = useRef(false);

  useEffect(() => {
    latest.current = Number.isFinite(value) ? Math.max(0, value) : 0;
  }, [value]);

  // The demo arrives with a short history; adopt it once so the first painted
  // frame already shows the shape instead of a flat line.
  useEffect(() => {
    if (seeded.current || !seed || seed.length === 0) return;
    seeded.current = true;
    setSeries(padded(seed));
  }, [seed]);

  useEffect(() => {
    let timer: number | undefined;

    const sample = () => {
      setSeries((current) => [...current.slice(1), latest.current]);
    };
    const start = () => {
      if (timer !== undefined) return;
      timer = window.setInterval(sample, 1000);
    };
    const stop = () => {
      if (timer === undefined) return;
      window.clearInterval(timer);
      timer = undefined;
    };
    const onVisibility = () => {
      if (document.hidden) stop();
      else start();
    };

    if (!document.hidden) start();
    document.addEventListener("visibilitychange", onVisibility);
    return () => {
      stop();
      document.removeEventListener("visibilitychange", onVisibility);
    };
  }, []);

  const gradientId = useId();
  const peak = Math.max(1, ...series, latest.current);
  const step = WIDTH / (SAMPLES - 1);
  const coords = series.map((sample, index): [number, number] => {
    const x = index * step;
    const y = 50 - (Math.min(sample, peak) / peak) * 49;
    return [x, y];
  });
  const line = smoothPath(coords);
  const area = `${line} L ${WIDTH} ${HEIGHT} L 0 ${HEIGHT} Z`;

  return (
    <div className="speed-spark">
      <svg
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        preserveAspectRatio="none"
        role="img"
        aria-label={`${label}: ${formatSpeed(value)}`}
      >
        <defs>
          <linearGradient id={gradientId} x1="0" y1="0" x2="0" y2="1">
            <stop offset="0" stopColor="currentColor" stopOpacity="0.3" />
            <stop offset="1" stopColor="currentColor" stopOpacity="0" />
          </linearGradient>
        </defs>
        <path d={area} fill={`url(#${gradientId})`} stroke="none" />
        <path
          className="speed-spark-line"
          d={line}
          fill="none"
          stroke="currentColor"
          strokeWidth="2.4"
          strokeLinecap="round"
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
    </div>
  );
}
