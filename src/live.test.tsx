// @vitest-environment happy-dom
import { act } from "react";
import { createRoot } from "react-dom/client";
import { afterEach, beforeEach, describe, expect, it } from "vitest";
import {
  applyProgressBatch,
  applyTelemetry,
  retainActive,
  seedDemo,
  useLive,
  useSparkline,
  useTotals,
} from "./live";
import { EMPTY_TOTALS, telemetry, telemetryItem, totals } from "./test/fixtures";
import type { DownloadTelemetry, Telemetry } from "./types";

(globalThis as { IS_REACT_ACT_ENVIRONMENT?: boolean }).IS_REACT_ACT_ENVIRONMENT =
  true;

const cleanups: Array<() => void> = [];

function mountProbe<T>(useValue: () => T, initial: T) {
  const state = { renders: 0, value: initial };
  function Probe() {
    state.renders += 1;
    state.value = useValue();
    return null;
  }
  const container = document.createElement("div");
  document.body.append(container);
  const root = createRoot(container);
  act(() => {
    root.render(<Probe />);
  });
  cleanups.push(() => {
    act(() => root.unmount());
    container.remove();
  });
  return state;
}

const mountLive = (id: number) =>
  mountProbe<DownloadTelemetry | undefined>(() => useLive(id), undefined);

const mountSparkline = (id: number) =>
  mountProbe<number[]>(() => useSparkline(id), []);

const mountTotals = () => mountProbe<Telemetry>(() => useTotals(), EMPTY_TOTALS);

beforeEach(() => {
  seedDemo({}, {}, EMPTY_TOTALS);
});

afterEach(() => {
  for (const cleanup of cleanups.splice(0)) cleanup();
});

describe("live store subscriptions", () => {
  it("re-renders only the hooks whose snapshot changed when a batch targets one id", () => {
    seedDemo(
      {
        1: telemetry({ id: 1, downloadedBytes: 10, totalBytes: 100, speedBps: 1 }),
        2: telemetry({ id: 2, downloadedBytes: 20, totalBytes: 100, speedBps: 2 }),
      },
      { 1: [1], 2: [2] },
      totals({
        totalSpeedBps: 3,
        activeCount: 2,
        downloadedBytes: 30,
        totalBytes: 200,
        items: [
          telemetryItem({ id: 1, speedBps: 1, downloadedBytes: 10, totalBytes: 100, connections: 1 }),
          telemetryItem({ id: 2, speedBps: 2, downloadedBytes: 20, totalBytes: 100, connections: 1 }),
        ],
      }),
    );
    const live1 = mountLive(1);
    const live2 = mountLive(2);
    const spark1 = mountSparkline(1);
    const spark2 = mountSparkline(2);
    const all = mountTotals();
    const live1Ref = live1.value;
    const spark1Ref = spark1.value;
    const spark2Ref = spark2.value;

    const update = telemetry({
      id: 2,
      downloadedBytes: 60,
      totalBytes: 150,
      percent: 40,
      speedBps: 7,
      connectionsActive: 3,
    });
    act(() => {
      applyProgressBatch([update]);
    });

    // id 1 subscribers keep their exact snapshot references and never render.
    expect(live1.renders).toBe(1);
    expect(spark1.renders).toBe(1);
    expect(live1.value).toBe(live1Ref);
    expect(spark1.value).toBe(spark1Ref);

    // id 2 subscribers see the new payload and one appended sparkline sample.
    expect(live2.renders).toBe(2);
    expect(spark2.renders).toBe(2);
    expect(live2.value).toBe(update);
    expect(spark2.value).not.toBe(spark2Ref);
    expect(spark2.value).toEqual([2, 7]);

    // Totals merge only the matching item and recompute the byte/speed sums.
    expect(all.renders).toBe(2);
    expect(all.value.items[0].speedBps).toBe(1);
    expect(all.value.items[0].downloadedBytes).toBe(10);
    expect(all.value.items[1]).toEqual({
      id: 2,
      speedBps: 7,
      downloadedBytes: 60,
      totalBytes: 150,
      connections: 3,
    });
    expect(all.value.totalSpeedBps).toBe(8);
    expect(all.value.downloadedBytes).toBe(70);
    expect(all.value.totalBytes).toBe(250);
    expect(all.value.activeCount).toBe(2);
  });

  it("keeps the previous item objects and array when a queue item is unchanged", () => {
    const first = telemetry({ id: 1, downloadedBytes: 5, speedBps: 2 });
    seedDemo(
      { 1: first, 2: telemetry({ id: 2, downloadedBytes: 1, speedBps: 1 }) },
      {},
      totals({
        items: [telemetryItem({ id: 1, speedBps: 2, downloadedBytes: 5 })],
        totalSpeedBps: 2,
        downloadedBytes: 5,
      }),
    );
    const live = mountLive(1);
    const all = mountTotals();
    const beforeAll = all.value;

    // A batch that only carries another id never replaces id 1's entry.
    act(() => {
      applyProgressBatch([
        telemetry({ id: 2, downloadedBytes: 50, speedBps: 4, totalBytes: 80 }),
      ]);
    });
    expect(live.renders).toBe(1);
    expect(live.value).toBe(first);
    expect(all.renders).toBe(1);
    expect(all.value).toBe(beforeAll);
  });

  it("keeps per-id totals entries identical when the batch does not touch them", () => {
    seedDemo(
      {},
      {},
      totals({
        totalSpeedBps: 3,
        activeCount: 2,
        downloadedBytes: 30,
        totalBytes: 300,
        items: [
          telemetryItem({ id: 1, speedBps: 1, downloadedBytes: 10, totalBytes: 100 }),
          telemetryItem({ id: 2, speedBps: 2, downloadedBytes: 20, totalBytes: 200 }),
        ],
      }),
    );
    const all = mountTotals();
    const before = all.value;

    act(() => {
      applyProgressBatch([
        telemetry({ id: 1, downloadedBytes: 40, totalBytes: 110, speedBps: 5 }),
      ]);
    });
    expect(all.renders).toBe(2);
    expect(all.value).not.toBe(before);
    expect(all.value.items[1]).toBe(before.items[1]);
    expect(all.value.items[0]).not.toBe(before.items[0]);
  });

  it("returns a shared stable empty sparkline and undefined live entry for unknown ids", () => {
    seedDemo({}, {}, EMPTY_TOTALS);
    const live = mountLive(404);
    const sparkA = mountSparkline(404);
    const sparkB = mountSparkline(404);
    const emptyRef = sparkA.value;
    expect(live.value).toBeUndefined();
    expect(sparkA.value).toBe(sparkB.value);
    expect(sparkA.value).toEqual([]);

    act(() => {
      applyProgressBatch([telemetry({ id: 1, speedBps: 4 })]);
    });

    expect(live.renders).toBe(1);
    expect(sparkA.renders).toBe(1);
    expect(sparkB.renders).toBe(1);
    expect(sparkA.value).toBe(emptyRef);
    expect(sparkB.value).toBe(emptyRef);
  });
});

describe("applyTelemetry", () => {
  it("records one sparkline sample per active item and ignores identical snapshots", () => {
    const first = totals({
      totalSpeedBps: 5,
      activeCount: 1,
      downloadedBytes: 10,
      totalBytes: 20,
      items: [
        telemetryItem({
          id: 1,
          speedBps: 5,
          downloadedBytes: 10,
          totalBytes: 20,
          connections: 2,
        }),
      ],
    });
    const all = mountTotals();
    const spark = mountSparkline(1);
    const live = mountLive(1);
    expect(all.renders).toBe(1);
    expect(spark.renders).toBe(1);

    act(() => {
      applyTelemetry(first);
    });
    expect(all.renders).toBe(2);
    expect(all.value).toBe(first);
    expect(spark.renders).toBe(2);
    expect(spark.value).toEqual([5]);
    expect(live.renders).toBe(1);
    const sparkRef = spark.value;

    // Same numbers in fresh objects: still ignored, no render, no sample.
    act(() => {
      applyTelemetry({
        ...first,
        items: first.items.map((item) => ({ ...item })),
      });
    });
    expect(all.renders).toBe(2);
    expect(all.value).toBe(first);
    expect(spark.renders).toBe(2);
    expect(spark.value).toBe(sparkRef);

    // A single changed item field (connections) is a real change.
    const withConnections = totals({
      ...first,
      items: [{ ...first.items[0], connections: 3 }],
    });
    act(() => {
      applyTelemetry(withConnections);
    });
    expect(all.renders).toBe(3);
    expect(all.value).toBe(withConnections);
    expect(spark.renders).toBe(3);
    expect(spark.value).toEqual([5, 5]);
    const secondSparkRef = spark.value;

    // Telemetry with no active items updates totals but appends no sample.
    const idle = totals({ items: [] });
    act(() => {
      applyTelemetry(idle);
    });
    expect(all.renders).toBe(4);
    expect(all.value).toBe(idle);
    expect(all.value.items).toEqual([]);
    expect(spark.renders).toBe(3);
    expect(spark.value).toBe(secondSparkRef);

    // Repeating the idle snapshot is a no-op.
    act(() => {
      applyTelemetry(totals({ items: [] }));
    });
    expect(all.renders).toBe(4);
    expect(spark.renders).toBe(3);
  });

  it("samples every active item on each accepted telemetry refresh", () => {
    const snapshot = totals({
      totalSpeedBps: 30,
      activeCount: 2,
      items: [
        telemetryItem({ id: 1, speedBps: 10 }),
        telemetryItem({ id: 2, speedBps: 20 }),
      ],
    });
    const spark1 = mountSparkline(1);
    const spark2 = mountSparkline(2);
    act(() => {
      applyTelemetry(snapshot);
    });
    act(() => {
      applyTelemetry({ ...snapshot, totalSpeedBps: 31 });
    });
    expect(spark1.value).toEqual([10, 10]);
    expect(spark2.value).toEqual([20, 20]);
  });
});

describe("applyProgressBatch", () => {
  it("ignores empty batches without notifying subscribers", () => {
    seedDemo(
      { 1: telemetry({ id: 1, downloadedBytes: 10 }) },
      { 1: [3] },
      totals({ items: [telemetryItem({ id: 1, speedBps: 3 })] }),
    );
    const live = mountLive(1);
    const spark = mountSparkline(1);
    const all = mountTotals();
    const liveRef = live.value;
    const sparkRef = spark.value;
    const allRef = all.value;

    act(() => {
      applyProgressBatch([]);
    });

    expect(live.renders).toBe(1);
    expect(spark.renders).toBe(1);
    expect(all.renders).toBe(1);
    expect(live.value).toBe(liveRef);
    expect(spark.value).toBe(sparkRef);
    expect(all.value).toBe(allRef);
  });

  it("keeps unknown progress entries out of totals while storing them for their id", () => {
    seedDemo(
      {},
      {},
      totals({
        totalSpeedBps: 1,
        downloadedBytes: 10,
        totalBytes: 100,
        items: [telemetryItem({ id: 1, speedBps: 1, downloadedBytes: 10, totalBytes: 100 })],
      }),
    );
    const all = mountTotals();
    const unknown = mountLive(77);
    const before = all.value;

    act(() => {
      applyProgressBatch([
        telemetry({ id: 77, downloadedBytes: 5, totalBytes: 20, speedBps: 9 }),
      ]);
    });

    expect(unknown.renders).toBe(2);
    expect(unknown.value?.id).toBe(77);
    expect(unknown.value?.downloadedBytes).toBe(5);
    expect(all.renders).toBe(1);
    expect(all.value).toBe(before);
    expect(all.value.items).toHaveLength(1);
    expect(all.value.totalSpeedBps).toBe(1);
  });

  it("merges multiple entries into totals, recomputes sums and leaves siblings untouched", () => {
    const seedProgress = {
      1: telemetry({ id: 1, downloadedBytes: 10, totalBytes: 100, speedBps: 1 }),
      2: telemetry({ id: 2, downloadedBytes: 20, totalBytes: 200, speedBps: 2 }),
    };
    const seedTotals = totals({
      totalSpeedBps: 3,
      activeCount: 3,
      downloadedBytes: 30,
      totalBytes: 300,
      items: [
        telemetryItem({ id: 1, speedBps: 1, downloadedBytes: 10, totalBytes: 100, connections: 1 }),
        telemetryItem({ id: 2, speedBps: 2, downloadedBytes: 20, totalBytes: 200, connections: 2 }),
        telemetryItem({ id: 3, speedBps: 0, downloadedBytes: 0, totalBytes: 0, connections: 0 }),
      ],
    });
    seedDemo(seedProgress, {}, seedTotals);
    const live2 = mountLive(2);
    const spark2 = mountSparkline(2);
    const all = mountTotals();
    const seededItem2 = all.value.items[1];

    act(() => {
      applyProgressBatch([
        telemetry({ id: 1, downloadedBytes: 60, totalBytes: 200, speedBps: 9, connectionsActive: 4 }),
        telemetry({ id: 3, downloadedBytes: 5, totalBytes: 50, speedBps: 3, connectionsActive: 2 }),
      ]);
    });

    expect(live2.renders).toBe(1);
    expect(spark2.renders).toBe(1);
    expect(all.renders).toBe(2);
    expect(all.value.activeCount).toBe(3);
    expect(all.value.items[1]).toBe(seededItem2);
    expect(all.value.items[0]).toEqual({
      id: 1,
      speedBps: 9,
      downloadedBytes: 60,
      totalBytes: 200,
      connections: 4,
    });
    expect(all.value.items[2]).toEqual({
      id: 3,
      speedBps: 3,
      downloadedBytes: 5,
      totalBytes: 50,
      connections: 2,
    });
    expect(all.value.totalSpeedBps).toBe(14);
    expect(all.value.downloadedBytes).toBe(85);
    expect(all.value.totalBytes).toBe(450);
  });

  it("resolves duplicate ids in one batch to the last payload and records each sample", () => {
    seedDemo({}, {}, EMPTY_TOTALS);
    const live = mountLive(1);
    const spark = mountSparkline(1);
    act(() => {
      applyProgressBatch([
        telemetry({ id: 1, downloadedBytes: 10, speedBps: 1 }),
        telemetry({ id: 1, downloadedBytes: 20, speedBps: 2 }),
      ]);
    });
    expect(live.value?.downloadedBytes).toBe(20);
    expect(live.value?.speedBps).toBe(2);
    expect(spark.value).toEqual([1, 2]);
  });

  it("applies overlapping batches in arrival order (last write wins)", () => {
    seedDemo(
      {},
      {},
      totals({
        totalSpeedBps: 0,
        downloadedBytes: 0,
        totalBytes: 0,
        items: [telemetryItem({ id: 1 })],
      }),
    );
    const live = mountLive(1);
    const all = mountTotals();

    act(() => {
      applyProgressBatch([
        telemetry({ id: 1, downloadedBytes: 100, totalBytes: 500, speedBps: 10, connectionsActive: 4 }),
      ]);
    });
    // A retried or out-of-order older event arrives second.
    act(() => {
      applyProgressBatch([
        telemetry({ id: 1, downloadedBytes: 40, totalBytes: 500, speedBps: 4, connectionsActive: 2 }),
      ]);
    });

    expect(live.value?.downloadedBytes).toBe(40);
    expect(live.value?.speedBps).toBe(4);
    expect(all.value.items[0].downloadedBytes).toBe(40);
    expect(all.value.items[0].speedBps).toBe(4);
    expect(all.value.totalSpeedBps).toBe(4);
    expect(all.value.downloadedBytes).toBe(40);
  });

  it("caps each sparkline at the last 60 samples", () => {
    seedDemo({}, {}, EMPTY_TOTALS);
    const spark = mountSparkline(1);
    act(() => {
      for (let speed = 0; speed < 75; speed += 1) {
        applyProgressBatch([telemetry({ id: 1, speedBps: speed })]);
      }
    });
    expect(spark.value).toHaveLength(60);
    expect(spark.value[0]).toBe(15);
    expect(spark.value[59]).toBe(74);
  });
});

describe("retainActive", () => {
  it("drops progress and sparklines for removed ids and only re-renders affected hooks", () => {
    seedDemo(
      {
        1: telemetry({ id: 1, downloadedBytes: 10 }),
        2: telemetry({ id: 2, downloadedBytes: 20 }),
      },
      { 1: [1], 2: [2], 99: [9] },
      totals({ items: [telemetryItem({ id: 2, downloadedBytes: 20 })] }),
    );
    const live1 = mountLive(1);
    const live2 = mountLive(2);
    const spark1 = mountSparkline(1);
    const spark2 = mountSparkline(2);
    const emptySpark = mountSparkline(404);
    const all = mountTotals();
    const live2Ref = live2.value;
    const spark2Ref = spark2.value;
    const allRef = all.value;
    expect(spark1.value).toEqual([1]);
    expect(emptySpark.value).not.toBe(spark1.value);

    // Download 1 finished or was removed; only download 2 is still active.
    act(() => {
      retainActive(new Set([2]));
    });

    expect(live1.renders).toBe(2);
    expect(live1.value).toBeUndefined();
    expect(spark1.renders).toBe(2);
    expect(spark1.value).toBe(emptySpark.value);
    expect(spark1.value).toEqual([]);
    expect(live2.renders).toBe(1);
    expectLiveUnchanged(live2, live2Ref);
    expect(spark2.renders).toBe(1);
    expect(spark2.value).toBe(spark2Ref);
    expect(all.renders).toBe(1);
    expect(all.value).toBe(allRef);
  });

  it("does not notify when nothing needs to be dropped", () => {
    seedDemo(
      { 2: telemetry({ id: 2 }) },
      { 2: [4] },
      totals({ activeCount: 1 }),
    );
    const live2 = mountLive(2);
    const spark2 = mountSparkline(2);
    const all = mountTotals();

    act(() => {
      retainActive(new Set([2, 3]));
    });
    expect(live2.renders).toBe(1);
    expect(spark2.renders).toBe(1);
    expect(all.renders).toBe(1);

    // Ids without entries are harmless and still count as no change.
    act(() => {
      retainActive(new Set());
    });
    expect(live2.renders).toBe(2);
    expect(live2.value).toBeUndefined();
    expect(spark2.renders).toBe(2);
    expect(spark2.value).toEqual([]);
    expect(all.renders).toBe(1);
  });

  it("cleans orphan sparklines and ignores repeated cleanup of an empty store", () => {
    seedDemo({}, { 4: [1, 2, 3] }, EMPTY_TOTALS);
    const spark4 = mountSparkline(4);
    expect(spark4.value).toEqual([1, 2, 3]);

    act(() => {
      retainActive(new Set([4]));
    });
    expect(spark4.renders).toBe(1);

    act(() => {
      retainActive(new Set());
    });
    expect(spark4.renders).toBe(2);
    expect(spark4.value).toEqual([]);

    act(() => {
      retainActive(new Set());
    });
    expect(spark4.renders).toBe(2);
  });
});

describe("seedDemo", () => {
  it("replaces all three slices and notifies subscribers", () => {
    seedDemo(
      { 1: telemetry({ id: 1, speedBps: 99 }) },
      { 1: [9] },
      totals({ totalSpeedBps: 99, activeCount: 1 }),
    );
    const live1 = mountLive(1);
    const live2 = mountLive(2);
    const spark1 = mountSparkline(1);
    const all = mountTotals();
    const progressRecord = { 2: telemetry({ id: 2, speedBps: 5, downloadedBytes: 7 }) };
    const sparklineRecord = { 2: [5, 6] };
    const telemetrySnapshot = totals({
      totalSpeedBps: 5,
      activeCount: 1,
      downloadedBytes: 7,
      items: [telemetryItem({ id: 2, speedBps: 5, downloadedBytes: 7 })],
    });

    act(() => {
      seedDemo(progressRecord, sparklineRecord, telemetrySnapshot);
    });

    expect(live1.value).toBeUndefined();
    expect(live2.value).toBe(progressRecord[2]);
    expect(spark1.value).toEqual([]);
    expect(all.value).toBe(telemetrySnapshot);
    expect(live2.renders).toBe(2);
    expect(all.renders).toBe(2);
  });
});

function expectLiveUnchanged(
  probe: { renders: number; value: DownloadTelemetry | undefined },
  ref: DownloadTelemetry | undefined,
) {
  expect(probe.renders).toBe(1);
  expect(probe.value).toBe(ref);
}
