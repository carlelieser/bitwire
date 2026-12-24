import { appendFile } from "node:fs/promises";
import { loadavg } from "node:os";
import { waitFor } from "../run/wait.ts";

/** A-107: a guest starts only when the host's 5-minute load is at most this. */
export const START_LOAD_LIMIT = 8;

/** The host's load averages, read once: 1, 5 and 15 minutes. */
export type LoadReading = { one: number; five: number; fifteen: number };

export type LoadSource = () => LoadReading;

export const hostLoad: LoadSource = () => {
  const [one = 0, five = 0, fifteen = 0] = loadavg();
  return { one, five, fifteen };
};

/** Gates guest starts on the host's load and logs the load at each start and stop (A-107). */
export class LoadGate {
  private readonly logPath: string;
  private readonly read: LoadSource;
  private readonly pollMs: number;

  constructor(logPath: string, read: LoadSource = hostLoad, pollMs = 30_000) {
    this.logPath = logPath;
    this.read = read;
    this.pollMs = pollMs;
  }

  /** Waits, up to the bound, for the 5-minute load to fall to the limit; then logs the start. */
  async beforeStart(boundMs: number): Promise<void> {
    const isLow = () => (this.read().five <= START_LOAD_LIMIT ? true : undefined);
    if (!isLow()) await this.log("start held: 5-minute load above 8");
    await waitFor(`host 5-minute load at most ${START_LOAD_LIMIT}`, boundMs, async () => isLow() ?? (await pause(this.pollMs), undefined));
    await this.log("guest start");
  }

  async afterStop(): Promise<void> {
    await this.log("guest stop");
  }

  private async log(event: string): Promise<void> {
    const { one, five, fifteen } = this.read();
    await appendFile(this.logPath, `${new Date().toISOString()} ${event} · load ${one.toFixed(2)} ${five.toFixed(2)} ${fifteen.toFixed(2)}\n`);
  }
}

function pause(ms: number): Promise<void> {
  return new Promise((resolve) => setTimeout(resolve, ms));
}
