import { afterEach, describe, expect, it, vi } from "vitest";

import { focusMarked } from "./sheetFocus";

function opening(marked: { focus: () => void } | null) {
  const event = { currentTarget: { querySelector: () => marked }, preventDefault: vi.fn() };
  focusMarked(event as unknown as Event);
  return event;
}

describe("focusMarked", () => {
  afterEach(() => {
    vi.useRealTimers();
  });

  it("focuses the field marked autofocus instead of the first one", () => {
    vi.useFakeTimers();
    const marked = { focus: vi.fn() };
    const event = opening(marked);

    vi.runAllTimers();

    expect(event.preventDefault).toHaveBeenCalled();
    expect(marked.focus).toHaveBeenCalled();
  });

  it("leaves the dialog to focus the first field when none is marked", () => {
    expect(opening(null).preventDefault).not.toHaveBeenCalled();
  });
});
