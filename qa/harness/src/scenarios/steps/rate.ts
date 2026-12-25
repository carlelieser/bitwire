import { setTimeout as delay } from "node:timers/promises";
import type { ScenarioContext } from "../../run/context.ts";
import { engineOf } from "./jobs.ts";

/** A download rate measured from the engine's byte count over a window. */
export type Measured = { bytes: number; seconds: number; rate: number };

/** One reading of the job's bytes, timed at the middle of the engine call so its own length does not skew the rate. */
async function sample(context: ScenarioContext, jobId: string): Promise<{ bytes: number; at: number }> {
  const before = Date.now();
  const job = await engineOf(context).job(jobId);
  return { bytes: job.completedBytes, at: (before + Date.now()) / 2 };
}

/** Measures the job's rate over `windowMs`, from two readings of the engine's count of bytes it has. */
export async function measureRate(context: ScenarioContext, jobId: string, windowMs: number): Promise<Measured> {
  const first = await sample(context, jobId);
  await delay(windowMs);
  const last = await sample(context, jobId);
  const seconds = (last.at - first.at) / 1000;
  const bytes = last.bytes - first.bytes;
  return { bytes, seconds, rate: bytes / seconds };
}

/** Whether a measured rate is within `tolerance` (0.03 for ±3 %) of the cap. */
export function isWithin(measured: Measured, cap: number, tolerance: number): boolean {
  return Math.abs(measured.rate - cap) <= cap * tolerance;
}

/** A rate as the report shows it: decimal MB/s to three places, with the bytes and seconds it came from. */
export function describeRate(measured: Measured): string {
  return `${(measured.rate / 1e6).toFixed(3)} MB/s (${measured.bytes} bytes in ${measured.seconds.toFixed(2)} s)`;
}
