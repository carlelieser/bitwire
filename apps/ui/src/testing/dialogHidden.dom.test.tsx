// The page behind a modal dialog stays `aria-hidden` in jsdom after it closes
// when the timers were advanced past the dialog's opening: Kobalte clears the
// attribute in a timeout and an animation frame, so a test lets those run
// before looking at the page.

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
