import { setTimeout as delay } from "node:timers/promises";

export class WaitTimeout extends Error {}

const POLL_MS = 100;

/**
 * Polls `probe` until it yields a value, failing with the condition's name past the bound.
 * Every step of a scenario waits this way: on a stated condition, never a fixed time (A-48).
 */
export async function waitFor<T>(condition: string, boundMs: number, probe: () => Promise<T | undefined>): Promise<T> {
  const deadline = Date.now() + boundMs;
  for (;;) {
    const value = await probe();
    if (value !== undefined) return value;
    if (Date.now() >= deadline) throw new WaitTimeout(`waited ${boundMs} ms for: ${condition}`);
    await delay(POLL_MS);
  }
}
