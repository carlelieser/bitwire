import { mkdtemp, readFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { LoadGate, type HostReading } from "./load.ts";

async function logFile(): Promise<string> {
  return join(await mkdtemp(join(tmpdir(), "qa-load-")), "load.log");
}

const fast = { pollMs: 1, stopAfterMs: 30 };
const steady = (cpuInUse: number, memoryFree = 80) => async (): Promise<HostReading> => ({ cpuInUse, memoryFree });
const sequence = (readings: HostReading[]) => {
  let index = 0;
  return async () => readings[Math.min(index++, readings.length - 1)] as HostReading;
};

describe("LoadGate", () => {
  it("starts at once and logs the CPU figure at 50 % in use", async () => {
    const path = await logFile();
    await new LoadGate(path, steady(50), fast).beforeStart(100);
    expect(await readFile(path, "utf8")).toMatch(/guest start · CPU in use 50\.0 % · memory free 80 %\n$/);
  });

  it("holds the start while CPU is above 50 %, then starts when it falls", async () => {
    const path = await logFile();
    const read = sequence([{ cpuInUse: 70, memoryFree: 80 }, { cpuInUse: 60, memoryFree: 80 }, { cpuInUse: 30, memoryFree: 80 }]);
    await new LoadGate(path, read, fast).beforeStart(1_000);
    const log = await readFile(path, "utf8");
    expect(log.match(/start held/g)).toHaveLength(1);
    expect(log).toMatch(/guest start · CPU in use 30\.0 %/);
  });

  it("does not start while free memory is under 10 %", async () => {
    const path = await logFile();
    await expect(new LoadGate(path, steady(10, 9), fast).beforeStart(50)).rejects.toThrow(/memory free at least 10/);
  });

  it("logs the stop with the CPU figure", async () => {
    const path = await logFile();
    await new LoadGate(path, steady(12.34), fast).afterStop();
    expect(await readFile(path, "utf8")).toMatch(/guest stop · CPU in use 12\.3 %/);
  });

  it("stops the guest once CPU stays above 90 % past the limit", async () => {
    const path = await logFile();
    let stops = 0;
    const end = new LoadGate(path, steady(95), fast).watch(async () => void stops++, 5);
    await new Promise((resolve) => setTimeout(resolve, 80));
    end();
    expect(stops).toBeGreaterThan(0);
    expect(await readFile(path, "utf8")).toContain("guest stopped: CPU above 90 %");
  });

  it("does not stop a guest whose CPU dips to 90 % or below before the limit", async () => {
    const path = await logFile();
    let stops = 0;
    const burst = [...Array(12).fill({ cpuInUse: 95, memoryFree: 80 }), ...Array(2).fill({ cpuInUse: 85, memoryFree: 80 })];
    const end = new LoadGate(path, sequence(Array(40).fill(burst).flat()), { pollMs: 1, stopAfterMs: 250 }).watch(async () => void stops++, 5);
    await new Promise((resolve) => setTimeout(resolve, 700));
    end();
    expect(stops).toBe(0);
  });
});
