// The page behind a modal dialog stays `aria-hidden` in jsdom after it closes
// when the timers were advanced past the dialog's opening (#577 item 4):
// Kobalte puts the attribute on and takes it off in a timeout and an animation
// frame, so the take-off has not run when the dialog is gone. A test that
// looks at the page after a close lets those run first.

import { render, screen } from "@solidjs/testing-library";
import { createSignal, Show } from "solid-js";
import { describe, expect, it } from "vitest";

import { ConfirmDialog } from "../components";
import { afterTypedAhead, person, settleDialogClose } from "./user";

function page() {
  const [isOpen, setOpen] = createSignal(true);
  render(() => (
    <>
      <button type="button">Page</button>
      <Show when={isOpen()}>
        <ConfirmDialog title="Remove Fonts?" body="Two downloads." keep="Keep" confirm="Remove" onClose={() => setOpen(false)} onConfirm={() => undefined} />
      </Show>
    </>
  ));
}

describe("the page after a dialog closes", () => {
  it("is visible to the accessibility tree once the close has settled", async () => {
    page();
    await afterTypedAhead();

    await person().click(screen.getByRole("button", { name: "Keep" }));
    await settleDialogClose();

    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(screen.getByRole("button", { name: "Page" })).toBeTruthy();
    expect(document.querySelector("[aria-hidden='true']:not(svg)")).toBeNull();
  });
});
