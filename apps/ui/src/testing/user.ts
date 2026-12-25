// The person at the keyboard and pointer in a DOM test.

import userEvent, { type UserEvent } from "@testing-library/user-event";
import { vi } from "vitest";

export function settle(): void {
  vi.advanceTimersByTime(0);
}

/** A question that just opened ignores all but Esc in its first 250 ms. */
export async function afterTypedAhead(): Promise<void> {
  await vi.advanceTimersByTimeAsync(250);
}

/** The dialog library clears `aria-hidden` in a timeout and an animation frame. */
export async function settleDialogClose(): Promise<void> {
  await vi.advanceTimersByTimeAsync(50);
}

/** Its pauses between actions run on the fake clock; call after the setup file's `useFakeTimers`. */
export function person(): UserEvent {
  return userEvent.setup({ advanceTimers: (ms) => vi.advanceTimersByTime(ms) });
}

export async function settleReads(): Promise<void> {
  await vi.advanceTimersByTimeAsync(0);
}

/** `false` does not rule out a truly `disabled` button; check `hasAttribute("disabled")` for that. */
export function isUnavailable(button: HTMLElement): boolean {
  return button.getAttribute("aria-disabled") === "true";
}
