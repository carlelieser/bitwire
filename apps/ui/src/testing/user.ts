// The person at the keyboard and pointer in a DOM test.

import userEvent, { type UserEvent } from "@testing-library/user-event";
import { vi } from "vitest";

/** Runs the timers a component set for "the next task", such as a deferred focus. */
export function settle(): void {
  vi.advanceTimersByTime(0);
}

/** Its pauses between actions run on the fake clock; call after the setup file's `useFakeTimers`. */
export function person(): UserEvent {
  return userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
}

/** Lets the reads a component started answer: promises settle, and timers due now run. */
export async function settleReads(): Promise<void> {
  await vi.advanceTimersByTimeAsync(0);
}

/** Whether a button is unavailable by `aria-disabled`: still focusable, and doing nothing when pressed. */
export function isUnavailable(button: HTMLElement): boolean {
  return button.getAttribute("aria-disabled") === "true";
}
