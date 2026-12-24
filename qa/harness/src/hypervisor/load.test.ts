import { mkdtemp, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { LoadGate, type LoadReading } from "./load.ts";

async function logFile(): Promise<string> {
  return join(await mkdtemp(join(tmpdir(), "qa-load-")), "load.log");
}

const steady = (five: number): (() => LoadReading) => () => ({ one: five, five, fifteen: five });

describe("LoadGate", () => {
  it("starts at once and logs the load when the 5-minute load is at most 8", async () => {
    const path = await logFile();
    await new LoadGate(path, steady(8), 1).beforeStart(100);
    const log = await readFile(path, "utf8");
    expect(log).toMatch(/guest start · load 8\.00 8\.00 8\.00\n$/);
  });

  it("holds the start while the load is above 8, then starts when it falls", async () => {
    const path = await logFile();
    const readings = [9, 9, 9, 7];
    let index = 0;
    const read = () => steady(readings[Math.min(index++, readings.length - 1)] ?? 7)();
    await new LoadGate(path, read, 1).beforeStart(1_000);
    const log = await readFile(path, "utf8");
    expect(log).toContain("start held");
    expect(log).toMatch(/guest start/);
  });

  it("refuses to start when the load stays above 8 past the bound", async () => {
    const path = await logFile();
    await expect(new LoadGate(path, steady(12), 5).beforeStart(50)).rejects.toThrow(/load at most 8/);
  });

  it("logs the stop with the load", async () => {
    const path = await logFile();
    await new LoadGate(path, steady(3), 1).afterStop();
    expect(await readFile(path, "utf8")).toMatch(/guest stop · load 3\.00/);
  });
});
