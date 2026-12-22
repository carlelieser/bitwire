import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { StatusLimit } from "../limits/StatusLimit";
import { person, settle } from "../testing/user";
import { isDialogShowing } from "./dialogShowing";
import { Popover } from "./Popover";
import { Sheet } from "./Sheet";

describe("isDialogShowing", () => {
  it("is true while a dialog or an alert dialog is in the document", () => {
    expect(isDialogShowing()).toBe(false);
    const dialog = render(() => <div role="dialog" />);
    expect(isDialogShowing()).toBe(true);
    dialog.unmount();
    const alert = render(() => <div role="alertdialog" />);
    expect(isDialogShowing()).toBe(true);
    alert.unmount();
    expect(isDialogShowing()).toBe(false);
  });

  it("is false while only a popover is open, and true again once a sheet opens over it", () => {
    const [isSheetOpen, setSheetOpen] = createSignal(false);
    render(() => (
      <>
        <Popover label="Filter downloads" isOpen={true} onOpenChange={() => undefined} trigger={<>Filter</>}>
          Fields
        </Popover>
        <Sheet title="Add download" isOpen={isSheetOpen()} onClose={() => undefined} footer={<></>}>
          Body
        </Sheet>
      </>
    ));

    expect(screen.getByRole("dialog", { name: "Filter downloads" })).toBeTruthy();
    expect(isDialogShowing()).toBe(false);
    setSheetOpen(true);
    expect(isDialogShowing()).toBe(true);
  });

  it("is false while the status bar's speed limit popover is open", async () => {
    const limit = { current: () => null, presets: () => [], set: () => Promise.resolve() };
    render(() => <StatusLimit limit={limit} isDimmed={false} />);
    await person().click(screen.getByRole("button", { name: /^Speed limit/ }));
    settle();

    expect(document.querySelector('[role="dialog"]')).not.toBeNull();
    expect(isDialogShowing()).toBe(false);
  });
});
