/* Measured performance numbers shown in the Benchmarks section. Every value
   is copied from the real evidence files in docs/perf/ of the Zylra repo
   (commit b82a1c3); nothing here is estimated or rounded to a nicer number.
   The chart formats them to one decimal place.

   Sources:
   - docs/perf/release-0.7.0-memory.json — final 0.7.0 binary (panic = unwind),
     20 PSS samples at 0.5 s, single run, 2026-12-25.
   - docs/perf/stage4-unwind.md — method and caveats for that run.
   - docs/perf/memory-baseline.md — Zylra 0.6.3 and Prism 1.4.3 baseline.
   - docs/perf/stage3-fragments-speed.json — 4/8/16/32 connection sweep on
     1.0.1 (yt-dlp 2026.12.12), median of three runs each. */

export const PERF_REPO = "https://github.com/Aetherdz/zylra/blob/main/docs/perf";

export const PERF_SOURCES = {
  memory: `${PERF_REPO}/release-0.7.0-memory.json`,
  notes: `${PERF_REPO}/stage4-unwind.md`,
  fragments: `${PERF_REPO}/stage3-fragments-speed.json`,
  baseline: `${PERF_REPO}/memory-baseline.md`,
} as const;

export interface MemoryCompareRow {
  /** Copy key holding the scenario label. */
  label: "perfIdle" | "perfHidden" | "perfDownloads";
  /** Zylra 0.7.0 median PSS, MiB. */
  zylra: number;
  /** Prism 1.4.3 median PSS, MiB. */
  prism: number;
}

/** Scenarios measured in both Zylra 0.7.0 and Prism 1.4.3 (median PSS, MiB). */
export const MEMORY_VS_PRISM: MemoryCompareRow[] = [
  { label: "perfIdle", zylra: 213.85, prism: 273.2 },
  { label: "perfHidden", zylra: 47.68, prism: 154.6 },
  { label: "perfDownloads", zylra: 231.88, prism: 305.8 },
];

export interface MemoryDeltaRow {
  label:
    | "perfIdle"
    | "perfHidden"
    | "perfDownloads"
    | "perfHistory"
    | "perfYtdlp"
    | "perf7z";
  /** Zylra 0.6.3 baseline median PSS, MiB. */
  before: number;
  /** Zylra 0.7.0 median PSS, MiB. */
  after: number;
  /** Prism 1.4.3 median PSS, MiB when measured for this scenario. */
  prism: number | null;
}

/** All six core scenarios: 0.6.3 baseline, 0.7.0 release, Prism where run. */
export const MEMORY_TABLE: MemoryDeltaRow[] = [
  { label: "perfIdle", before: 224.4, after: 213.85, prism: 273.2 },
  { label: "perfHidden", before: 49.5, after: 47.68, prism: 154.6 },
  { label: "perfDownloads", before: 254.5, after: 231.88, prism: 305.8 },
  { label: "perfHistory", before: 955.7, after: 216.69, prism: null },
  { label: "perfYtdlp", before: 369.5, after: 333.61, prism: null },
  { label: "perf7z", before: 327.6, after: 240.08, prism: null },
];

export interface FragmentRow {
  connections: number;
  /** Median wall time in seconds. */
  seconds: number;
  /** Median throughput in MiB/s. */
  mibPerSec: number;
}

/** Local 40 s / 40-segment HLS fixture, 300 KB/s cap per connection. */
export const FRAGMENT_SWEEP: FragmentRow[] = [
  { connections: 4, seconds: 6.29, mibPerSec: 1.1 },
  { connections: 8, seconds: 3.5, mibPerSec: 1.98 },
  { connections: 16, seconds: 2.06, mibPerSec: 3.36 },
  { connections: 32, seconds: 1.54, mibPerSec: 4.48 },
];

/** Formats 213.85 as "213.9" for display (plain toFixed(1) yields 213.8
    because the binary value sits just below the half). */
export function fixed1(value: number): string {
  return (Math.round((value + Number.EPSILON) * 10) / 10).toFixed(1);
}

/** Signed change from before to after, e.g. "−4.7%". */
export function deltaPercent(before: number, after: number): string {
  const pct = ((after - before) / before) * 100;
  const sign = pct > 0 ? "+" : pct < 0 ? "−" : "";
  return `${sign}${Math.abs(pct).toFixed(1)}%`;
}
