import { execFile } from "node:child_process";
import { appendFile } from "node:fs/promises";
import { promisify } from "node:util";
import { waitFor } from "../run/wait.ts";

const run = promisify(execFile);

/** A-112: a guest starts only at this much host CPU in use or less, in percent. */
export const START_CPU_LIMIT = 50;
/** A-112: no start while the system-wide free memory is under this, in percent. */
export const START_MEMORY_FREE = 10;
/** A-112: a running guest is stopped after this long above `STOP_CPU_LIMIT`. */
export const STOP_AFTER_MS = 5 * 60_000;
export const STOP_CPU_LIMIT = 90;

/** One reading of the host: CPU in use (100 − idle) and free memory, both in percent. */
export type HostReading = { cpuInUse: number; memoryFree: number };

export type HostSource = () => Promise<HostReading>;

/** Reads the CPU from `top -l 2 -s 5 -n 0`'s second "CPU usage" line and memory from `memory_pressure`. */
export const macHost: HostSource = async () => {
  const top = (await run("top", ["-l", "2", "-s", "5", "-n", "0"])).stdout;
  const idle = [...top.matchAll(/CPU usage:.*?([\d.]+)% idle/g)].at(-1)?.[1];
  const pressure = (await run("memory_pressure", [])).stdout;
  const free = /memory free percentage:\s*(\d+)%/.exec(pressure)?.[1];
  if (idle === undefined || free === undefined) throw new Error("host reading: top or memory_pressure gave no figure");
  return { cpuInUse: 100 - Number(idle), memoryFree: Number(free) };
};

/** Gates guest starts on the host's CPU and memory, logs them at each start and stop (A-112). */
export class LoadGate {
  private readonly logPath: string;
  private readonly read: HostSource;
  private readonly pollMs: number;
  private readonly stopAfterMs: number;
  private overSince: number | undefined;

  constructor(logPath: string, read: HostSource = macHost, timing = { pollMs: 30_000, stopAfterMs: STOP_AFTER_MS }) {
    this.logPath = logPath;
    this.read = read;
    this.pollMs = timing.pollMs;
    this.stopAfterMs = timing.stopAfterMs;
  }

  /** Waits, up to the bound, for CPU in use ≤ 50 % and free memory ≥ 10 %; then logs the start. */
  async beforeStart(boundMs: number): Promise<void> {
    let isHeldLogged = false;
    await waitFor(`host CPU in use at most ${START_CPU_LIMIT} % and memory free at least ${START_MEMORY_FREE} %`, boundMs, async () => {
      const reading = await this.read();
      if (isStartable(reading)) return reading;
      if (!isHeldLogged) await this.log("start held", reading);
      isHeldLogged = true;
      await pause(this.pollMs);
      return undefined;
    }).then((reading) => this.log("guest start", reading));
  }

  /** Samples while the guest runs; calls `onOverload` once the CPU has stayed above 90 % for 5 minutes. */
  watch(onOverload: () => Promise<void>, sampleMs = 60_000): () => void {
    this.overSince = undefined;
    // A failed reading is written to the run's host log as evidence; the next sample tries again.
    const record = (error: unknown) => appendFile(this.logPath, `${new Date().toISOString()} host reading failed: ${String(error)}\n`);
    const timer = setInterval(() => void this.sample(onOverload).catch(record), sampleMs);
    return () => clearInterval(timer);
  }

  async afterStop(): Promise<void> {
    await this.log("guest stop", await this.read());
  }

  private async sample(onOverload: () => Promise<void>): Promise<void> {
    const reading = await this.read();
    if (reading.cpuInUse <= STOP_CPU_LIMIT) {
      this.overSince = undefined;
      return;
    }
    this.overSince ??= Date.now();
    if (Date.now() - this.overSince < this.stopAfterMs) return;
    this.overSince = undefined;
    await this.log("guest stopped: CPU above 90 % for 5 minutes", reading);
    await onOverload();
  }

  private async log(event: string, reading: HostReading): Promise<void> {
    const figures = `CPU in use ${reading.cpuInUse.toFixed(1)} % · memory free ${reading.memoryFree} %`;
    await appendFile(this.logPath, `${new Date().toISOString()} ${event} · ${figures}\n`);
  }
}

function isStartable(reading: HostReading): boolean {
  return reading.cpuInUse <= START_CPU_LIMIT && reading.memoryFree >= START_MEMORY_FREE;
}

function pause(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
