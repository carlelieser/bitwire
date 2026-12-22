import { describe, expect, it } from "vitest";

import { cellCapacity, cellRange, cells, summary } from "./segments";

const connection = (start: number, end: number) => ({ remaining: [start, end], bytesPerSecond: 1, isRacer: false, retries: 0, status: "downloading" as const });

describe("segment map", () => {
  it("fills the default pane with eight rows of whole cells", () => {
    expect(cellCapacity(328)).toBe(47 * 8);
    expect(cellCapacity(0)).toBe(0);
  });

  it("marks a cell complete only when all its bytes are written", () => {
    const segments = { size: 100, complete: [[0, 25], [40, 60]] };

    expect(cells(segments, [], 10)).toEqual(["done", "done", "missing", "missing", "done", "done", "missing", "missing", "missing", "missing"]);
  });

  it("marks the cell each connection writes into, not all it has left", () => {
    const segments = { size: 100, complete: [[0, 25]] };

    expect(cells(segments, [connection(25, 60), connection(60, 100), connection(90, 90)], 5)).toEqual(["done", "active", "missing", "active", "missing"]);
  });

  it("finds where a connection is when its range lags behind what is written", () => {
    const segments = { size: 100, complete: [[0, 45]] };

    expect(cells(segments, [connection(10, 60), connection(20, 45)], 5)).toEqual(["done", "done", "active", "missing", "missing"]);
  });

  it("covers every byte once when the size doesn't divide evenly", () => {
    const ranges = Array.from({ length: 7 }, (_, index) => cellRange(index, 7, 100));

    expect(ranges[0]?.[0]).toBe(0);
    expect(ranges[6]?.[1]).toBe(100);
    ranges.slice(1).forEach(([start], index) => expect(start).toBe(ranges[index]?.[1]));
  });

  it("draws no more cells than there are bytes, and none without a size", () => {
    expect(cells({ size: 3, complete: [[0, 3]] }, [], 376)).toEqual(["done", "done", "done"]);
    expect(cells({ complete: [] }, [], 376)).toEqual([]);
  });

  it("marks a cell failed while any of its bytes failed verification", () => {
    const segments = { size: 100, complete: [[0, 40]], failed: [[45, 50]] };

    expect(cells(segments, [connection(40, 100)], 5)).toEqual(["done", "done", "failed", "missing", "missing"]);
  });

  it("counts failed cells in the summary", () => {
    expect(summary(["done", "active", "failed", "failed"])).toBe("1 of 4 blocks complete, 1 in progress, 2 failed");
    expect(summary(["done", "failed"])).toBe("1 of 2 blocks complete, 1 failed");
  });

  it("summarizes the counts", () => {
    expect(summary([...Array<"done">(1204).fill("done"), ...Array<"active">(6).fill("active"), ...Array<"missing">(590).fill("missing")])).toBe(
      `${(1204).toLocaleString()} of ${(1800).toLocaleString()} blocks complete, 6 in progress`,
    );
    expect(summary(["done", "done"])).toBe("2 of 2 blocks complete");
  });
});
