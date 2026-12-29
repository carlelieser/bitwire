import { describe, expect, it, vi } from "vitest";

import { ManualScheduler } from "../testing/manualScheduler";
import { focusMarked } from "./sheetFocus";

function opening(marked: { focus: () => void } | null, scheduler: ManualScheduler) {
  const event = { currentTarget: { querySelector: () => marked }, preventDefault: vi.fn() };
  focusMarked(event as unknown as Event, scheduler);
  return event;
}

describe("focusMarked", () => {
  it("focuses the field marked autofocus instead of the first one", () => {
    const scheduler = new ManualScheduler();
    const marked = { focus: vi.fn() };
    const event = opening(marked, scheduler);

    expect(marked.focus).not.toHaveBeenCalled();
    scheduler.advance(0);

    expect(event.preventDefault).toHaveBeenCalled();
    expect(marked.focus).toHaveBeenCalled();
  });

  it("leaves the dialog to focus the first field when none is marked", () => {
    expect(opening(null, new ManualScheduler()).preventDefault).not.toHaveBeenCalled();
  });
});
