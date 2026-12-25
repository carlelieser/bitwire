// The confirmations of Settings that the engine must accept (P-101 a, P-125
// item 2, #577 item 1): each stays open while the engine is asked, and shows a
// refusal inside with the focus on the safe button.

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { holdCalls } from "../testing/categoriesSection";
import { useBrowserFocus } from "../testing/browserFocus";
import { flush, openSection } from "../testing/settingsSection";

useBrowserFocus();

const dialog = () => screen.queryByRole("alertdialog");
const button = (name: string) => within(screen.getByRole("alertdialog")).getByRole("button", { name }) as HTMLButtonElement;
const LEFT = new Error("The engine left.");

interface Held {
  section: Parameters<typeof openSection>[0];
  method: Parameters<typeof holdCalls>[1];
  confirm: string;
  busy: string;
  safe: string;
  /** Opens the question, and answers what had the focus. */
  open: (section: Awaited<ReturnType<typeof openSection>>) => Promise<HTMLElement>;
}

const HELD: Record<string, Held> = {
  "Reset all settings": {
    section: "advanced",
    method: "settingsReset",
    confirm: "Reset",
    busy: "Resetting…",
    safe: "Keep",
    open: async ({ user }) => {
      const opener = screen.getByRole("button", { name: "Reset all settings" });
      await user.click(opener);
      return opener;
    },
  },
  "Overwrite existing files": {
    section: "downloads",
    method: "settingsPatch",
    confirm: "Use Overwrite",
    busy: "Overwriting…",
    safe: "Keep current setting",
    open: async ({ user }) => {
      const opener = screen.getByRole("button", { name: /^When a file already exists/ });
      await user.click(opener);
      await user.click(screen.getByRole("option", { name: "Overwrite" }));
      await flush();
      return opener;
    },
  },
  "Clear completed": {
    section: "downloads",
    method: "jobRemove",
    confirm: "Clear",
    busy: "Clearing…",
    safe: "Keep",
    open: async ({ user }) => {
      const opener = screen.getByRole("button", { name: "Clear completed" });
      await user.click(opener);
      await flush();
      return opener;
    },
  },
  "Skip certificate checks": {
    section: "advanced",
    method: "settingsPatch",
    confirm: "Skip checks",
    busy: "Skipping…",
    safe: "Cancel",
    open: async ({ user }) => {
      const opener = screen.getByRole("button", { name: "Add…" });
      await user.type(screen.getByRole("textbox", { name: "Host to add" }), "files.example");
      await user.click(opener);
      return opener;
    },
  },
};

async function pressed(name: string) {
  const held = HELD[name] as Held;
  const section = await openSection(held.section);
  const calls = holdCalls(section.engine, held.method);
  const opener = await held.open(section);
  await section.user.click(button(held.confirm));
  return { ...section, calls, held, opener };
}

describe.each(Object.keys(HELD))("%s, while the engine is asked", (name) => {
  it("stays open, with the pressed button busy and still focused, and the safe button off", async () => {
    const { user, calls, held } = await pressed(name);

    const busy = button(held.busy);
    expect(dialog()).not.toBeNull();
    expect(document.activeElement).toBe(busy);
    expect(busy.getAttribute("aria-busy")).toBe("true");
    expect(button(held.safe).disabled).toBe(true);
    await user.click(busy);
    expect(calls.asked).toHaveLength(1);
  });

  it("does nothing on Esc", async () => {
    const { user } = await pressed(name);

    await user.keyboard("{Escape}");

    expect(dialog()).not.toBeNull();
  });

  it("closes when the engine accepts, and gives the focus back to what opened it", async () => {
    const { calls, opener } = await pressed(name);

    calls.answer(0);
    await flush();

    expect(dialog()).toBeNull();
    expect(document.activeElement).toBe(opener);
  });

  it("shows a refusal inside, with the focus on the safe button, and can be pressed again", async () => {
    const { calls, held, user } = await pressed(name);

    calls.refuse(0, LEFT);
    await flush();

    expect(within(screen.getByRole("alertdialog")).getByRole("alert").textContent).toContain("The engine left.");
    expect(document.activeElement).toBe(button(held.safe));
    expect(button(held.confirm).getAttribute("aria-busy")).not.toBe("true");
    await user.click(button(held.confirm));
    expect(calls.asked).toHaveLength(2);
  });
});
