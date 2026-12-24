import { useSyncExternalStore } from "react";
import type { DownloadTelemetry, Telemetry } from "./types";

const MAX_SPARK_SAMPLES = 60;
const EMPTY_SPARKLINE: number[] = [];
const EMPTY_TOTALS: Telemetry = {
  totalSpeedBps: 0,
  activeCount: 0,
  downloadedBytes: 0,
  totalBytes: 0,
  items: [],
};

let progress: Record<number, DownloadTelemetry> = {};
let sparklines: Record<number, number[]> = {};
let totals: Telemetry = EMPTY_TOTALS;
const listeners = new Set<() => void>();

function subscribe(listener: () => void): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

function emit(): void {
  for (const listener of listeners) listener();
}

function appendSample(
  record: Record<number, number[]>,
  id: number,
  speedBps: number,
): void {
  const series = record[id] ?? EMPTY_SPARKLINE;
  record[id] = [...series.slice(-(MAX_SPARK_SAMPLES - 1)), speedBps];
}

function sameTelemetry(current: Telemetry, next: Telemetry): boolean {
  if (
    current.totalSpeedBps !== next.totalSpeedBps ||
    current.activeCount !== next.activeCount ||
    current.downloadedBytes !== next.downloadedBytes ||
    current.totalBytes !== next.totalBytes ||
    current.items.length !== next.items.length
  ) {
    return false;
  }
  return current.items.every((item, index) => {
    const other = next.items[index];
    return (
      item.id === other.id &&
      item.speedBps === other.speedBps &&
      item.downloadedBytes === other.downloadedBytes &&
      item.totalBytes === other.totalBytes &&
      item.connections === other.connections
    );
  });
}

/** Replaces the totals snapshot. An identical payload is ignored so a refresh
 * never causes a render. Also records one sparkline sample per active item,
 * matching what the old polling path did. */
export function applyTelemetry(next: Telemetry): void {
  if (sameTelemetry(totals, next)) return;
  totals = next;
  if (next.items.length > 0) {
    const nextSparklines = { ...sparklines };
    for (const item of next.items) {
      appendSample(nextSparklines, item.id, item.speedBps);
    }
    sparklines = nextSparklines;
  }
  emit();
}

/** Applies one `progress-batch`: per-id live entries, sparkline samples and
 * totals change, and only components whose snapshot actually changed render. */
export function applyProgressBatch(batch: DownloadTelemetry[]): void {
  if (batch.length === 0) return;
  const nextProgress = { ...progress };
  const nextSparklines = { ...sparklines };
  for (const item of batch) {
    nextProgress[item.id] = item;
    appendSample(nextSparklines, item.id, item.speedBps);
  }
  progress = nextProgress;
  sparklines = nextSparklines;
  if (totals.items.length > 0) {
    const byId = new Map(batch.map((item) => [item.id, item]));
    let found = false;
    const items = totals.items.map((item) => {
      const payload = byId.get(item.id);
      if (!payload) return item;
      found = true;
      return {
        ...item,
        speedBps: payload.speedBps,
        downloadedBytes: payload.downloadedBytes,
        totalBytes: payload.totalBytes,
        connections: payload.connectionsActive,
      };
    });
    if (found) {
      totals = {
        ...totals,
        items,
        totalSpeedBps: items.reduce((sum, item) => sum + item.speedBps, 0),
        downloadedBytes: items.reduce(
          (sum, item) => sum + item.downloadedBytes,
          0,
        ),
        totalBytes: items.reduce((sum, item) => sum + item.totalBytes, 0),
      };
    }
  }
  emit();
}

/** Drops live entries for downloads that are no longer in `downloading`. */
export function retainActive(activeIds: Set<number>): void {
  let changed = false;
  const nextProgress: Record<number, DownloadTelemetry> = {};
  for (const [key, entry] of Object.entries(progress)) {
    const id = Number(key);
    if (activeIds.has(id)) nextProgress[id] = entry;
    else changed = true;
  }
  const nextSparklines: Record<number, number[]> = {};
  for (const [key, series] of Object.entries(sparklines)) {
    const id = Number(key);
    if (activeIds.has(id)) nextSparklines[id] = series;
    else changed = true;
  }
  if (!changed) return;
  progress = nextProgress;
  sparklines = nextSparklines;
  emit();
}

/** Loads the static demo snapshot into the store (browser demo only). */
export function seedDemo(
  progressRecord: Record<number, DownloadTelemetry>,
  sparklineRecord: Record<number, number[]>,
  telemetrySnapshot: Telemetry,
): void {
  progress = { ...progressRecord };
  sparklines = { ...sparklineRecord };
  totals = telemetrySnapshot;
  emit();
}

export function useLive(id: number): DownloadTelemetry | undefined {
  return useSyncExternalStore(subscribe, () => progress[id]);
}

export function useSparkline(id: number): number[] {
  return useSyncExternalStore(
    subscribe,
    () => sparklines[id] ?? EMPTY_SPARKLINE,
  );
}

export function useTotals(): Telemetry {
  return useSyncExternalStore(subscribe, () => totals);
}
