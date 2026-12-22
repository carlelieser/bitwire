import { render, screen } from "@solidjs/testing-library";
import { createSignal, Show } from "solid-js";
import { describe, expect, it } from "vitest";

import { person, settle } from "../testing/user";
import { Sheet } from "./Sheet";

function Host() {
  const [isOpen, setOpen] = createSignal(false);
  return (
    <>
      <button type="button" onClick={() => setOpen(true)}>
        Open sheet
      </button>
      <button type="button">Outside</button>
      <Show when={isOpen()}>
        <Sheet title="Rename" isOpen={true} onClose={() => setOpen(false)} footer={<button type="button" onClick={() => setOpen(false)}>Done</button>}>
          <input aria-label="Name" />
        </Sheet>
      </Show>
    </>
  );
}

describe("sheet focus", () => {
  it("keeps Tab inside the sheet, wrapping at either end", async () => {
    const user = person();
    render(() => <Host />);
    await user.click(screen.getByRole("button", { name: "Open sheet" }));
    settle();
    const dialog = screen.getByRole("dialog");
    const seen: boolean[] = [];
    for (let press = 0; press < 4; press += 1) {
      await user.tab();
      seen.push(dialog.contains(document.activeElement));
    }
    await user.tab({ shift: true });
    seen.push(dialog.contains(document.activeElement));
    expect(seen).toEqual([true, true, true, true, true]);
  });

  it("returns focus to the button that opened it on Esc", async () => {
    const user = person();
    render(() => <Host />);
    const trigger = screen.getByRole("button", { name: "Open sheet" });
    await user.click(trigger);
    settle();
    await user.keyboard("{Escape}");
    settle();
    expect(screen.queryByRole("dialog")).toBeNull();
    expect(document.activeElement).toBe(trigger);
  });
});
