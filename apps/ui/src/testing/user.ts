// The person at the keyboard and pointer in a DOM test.

import userEvent, { type UserEvent } from "@testing-library/user-event";
import { vi } from "vitest";

/** Runs the timers a component set for "the next task", such as a deferred focus. */
export function settle(): void {
  vi.advanceTimersByTime(0);
}

/** Lets a question that just opened take keys: it ignores all but Esc in its first 250 ms (P-101 b). */
export async function afterTypedAhead(): Promise<void> {
  await vi.advanceTimersByTimeAsync(250);
}

/** Lets a dialog that just closed give the page back to the accessibility tree: the dialog library clears `aria-hidden` in a timeout and an animation frame, which a test that advanced the clock past the opening has not run yet. */
export async function settleDialogClose(): Promise<void> {
  await vi.advanceTimersByTimeAsync(50);
}

/** Its pauses between actions run on the fake clock; call after the setup file's `useFakeTimers`. */
export function person(): UserEvent {
  return userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
}

/** Lets the reads a component started answer: promises settle, and timers due now run. */
export async function settleReads(): Promise<void> {
  await vi.advanceTimersByTimeAsync(0);
}

/** Whether a button is `aria-disabled="true"`: still focusable, doing nothing when pressed. `false` does not show it is not truly `disabled`: check `hasAttribute("disabled")` for that. */
export function isUnavailable(button: HTMLElement): boolean {
  return button.getAttribute("aria-disabled") === "true";
}
