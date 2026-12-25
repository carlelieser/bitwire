// A confirmation whose change waits on the engine (P-101 a, P-125 item 2):
// it stays open, the pressed button keeps the focus and says it is busy, and a
// refusal shows inside with the focus on the safe button.

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { flush, holdCalls, openCategories } from "../testing/categoriesSection";
import { useBrowserFocus } from "../testing/browserFocus";

useBrowserFocus();

const dialog = () => screen.queryByRole("alertdialog");
const button = (name: string) => within(screen.getByRole("alertdialog")).getByRole("button", { name }) as HTMLButtonElement;
const LEFT = new Error("The engine left.");

interface Held {
  open: (section: Awaited<ReturnType<typeof openCategories>>) => Promise<void>;
  method: "settingsPatch" | "settingsReset";
  confirm: string;
  busy: string;
}

/** Every confirmation of the Categories section that asks the engine. */
const HELD: Record<string, Held> = {
  "Remove a category": {
    method: "settingsPatch",
    confirm: "Remove",
    busy: "Removing…",
    open: async ({ user }) => {
      await user.click(screen.getByRole("button", { name: "Remove Fonts" }));
      await flush();
    },
  },
  "Restore built-in categories": {
    method: "settingsReset",
    confirm: "Restore",
    busy: "Restoring…",
    open: async ({ user, engine }) => {
      await engine.settingsPatch({ "categories.user": [{ id: "podcasts", name: "Podcasts", extensions: [] }] });
      await flush();
      await user.click(screen.getByRole("button", { name: "Restore built-in categories" }));
    },
  },
  "Restore defaults of the section": {
    method: "settingsReset",
    confirm: "Restore",
    busy: "Restoring…",
    open: async ({ user }) => {
      await user.click(screen.getByRole("button", { name: "Restore defaults" }));
    },
  },
};

async function pressed(name: string) {
  const held = HELD[name] as Held;
  const section = await openCategories();
  const calls = holdCalls(section.engine, held.method);
  await held.open(section);
  await section.user.click(button(held.confirm));
  return { ...section, calls, held };
}

describe.each(Object.keys(HELD))("%s, while the engine is asked", (name) => {
  it("stays open, with the pressed button busy and still focused, and the safe button off", async () => {
    const { user, calls, held } = await pressed(name);

    const busy = button(held.busy);
    expect(dialog()).not.toBeNull();
    expect(document.activeElement).toBe(busy);
    expect(busy.getAttribute("aria-busy")).toBe("true");
    expect(button("Keep").disabled).toBe(true);
    await user.click(busy);
    expect(calls.asked).toHaveLength(1);
  });

  it("does nothing on Esc", async () => {
    const { user } = await pressed(name);

    await user.keyboard("{Escape}");

    expect(dialog()).not.toBeNull();
  });

  it("closes when the engine accepts", async () => {
    const { calls } = await pressed(name);

    calls.answer(0);
    await flush();

    expect(dialog()).toBeNull();
  });

  it("shows a refusal inside, with the focus on the safe button", async () => {
    const { calls, held } = await pressed(name);

    calls.refuse(0, LEFT);
    await flush();

    expect(within(screen.getByRole("alertdialog")).getByRole("alert").textContent).toContain("The engine left.");
    expect(document.activeElement).toBe(button("Keep"));
    expect(button(held.confirm).getAttribute("aria-busy")).not.toBe("true");
  });
});
