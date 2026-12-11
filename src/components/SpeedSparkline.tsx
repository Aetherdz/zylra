import { useEffect, useRef, useState } from "react";
import { formatSpeed } from "../format";

const SAMPLES = 60;
const WIDTH = 132;
const HEIGHT = 34;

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

  const peak = Math.max(1, ...series, latest.current);
  const step = WIDTH / (SAMPLES - 1);
  const points = series
    .map((sample, index) => {
      const x = index * step;
      const y = HEIGHT - 3 - (Math.min(sample, peak) / peak) * (HEIGHT - 8);
      return `${x.toFixed(1)},${y.toFixed(1)}`;
    })
    .join(" ");
  const area = `0,${HEIGHT} ${points} ${WIDTH},${HEIGHT}`;

  return (
    <div className="speed-spark">
      <svg
        viewBox={`0 0 ${WIDTH} ${HEIGHT}`}
        preserveAspectRatio="none"
        role="img"
        aria-label={`${label}: ${formatSpeed(value)}`}
      >
        <polygon className="speed-spark-area" points={area} />
        <polyline
          className="speed-spark-line"
          points={points}
          fill="none"
          stroke="currentColor"
          strokeWidth="1.6"
          strokeLinecap="round"
          strokeLinejoin="round"
          vectorEffect="non-scaling-stroke"
        />
      </svg>
    </div>
  );
}
