import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { flush, holdCalls, listed, openCategories } from "../../testing/categoriesSection";

const dialog = () => screen.queryByRole("alertdialog");
const inDialog = () => within(screen.getByRole("alertdialog"));
const button = (name: string) => inDialog().getByRole("button", { name }) as HTMLButtonElement;
const LEFT = new Error("The engine left.");

/** The person's Audio renamed, so the built-in ones can be restored. */
async function openRenamed() {
  const section = await openCategories();
  await section.engine.settingsPatch({ "categories.user": [{ id: "podcasts", name: "Podcasts", extensions: [] }] });
  await flush();
  return section;
}

/** Remove Fonts confirmed, the engine's answer held. */
async function removing() {
  const section = await openCategories();
  const held = holdCalls(section.engine, "settingsPatch");
  await section.user.click(screen.getByRole("button", { name: "Remove Fonts" }));
  await flush();
  await section.user.click(button("Remove"));
  return { ...section, held };
}

/** Restore confirmed, the engine's answer held. */
async function restoring() {
  const section = await openRenamed();
  const held = holdCalls(section.engine, "settingsReset");
  await section.user.click(screen.getByRole("button", { name: "Restore built-in categories" }));
  await section.user.click(button("Restore"));
  return { ...section, held };
}

describe("Settings Categories: a Remove question while the engine is asked", () => {
  it("stays open on Esc and Keep, with Keep off, then closes when the engine has taken it", async () => {
    const { user, held } = await removing();

    await user.keyboard("{Escape}");
    await user.click(button("Keep"));

    expect(dialog()).not.toBeNull();
    expect(button("Keep").disabled).toBe(true);
    held.answer(0);
    await flush();
    expect(dialog()).toBeNull();
  });

  it("shows a refusal that comes back late, with Keep and Remove on", async () => {
    const { user, held } = await removing();
    await user.keyboard("{Escape}");

    held.refuse(0, LEFT);
    await flush();

    expect(inDialog().getByRole("alert").textContent).toBe("Fonts was not removed. The engine left.");
    expect(button("Keep").disabled).toBe(false);
    expect(button("Remove").disabled).toBe(false);
    await user.click(button("Keep"));
    expect(dialog()).toBeNull();
    expect(listed("Your categories")).toContain("Fonts");
  });

  it("takes the old refusal away when Remove is pressed again, and shows a repeated one as a new alert", async () => {
    const { user, held } = await removing();
    held.refuse(0, LEFT);
    await flush();
    const first = inDialog().getByRole("alert");

    await user.click(button("Remove"));

    expect(inDialog().queryByRole("alert")).toBeNull();
    held.refuse(1, LEFT);
    await flush();
    const second = inDialog().getByRole("alert");
    expect(second.textContent).toBe("Fonts was not removed. The engine left.");
    expect(second).not.toBe(first);
  });
});

describe("Settings Categories: a Restore question while the engine is asked", () => {
  it("stays open on Esc and Keep, with Keep off, then closes when the engine has taken it", async () => {
    const { user, held } = await restoring();

    await user.keyboard("{Escape}");
    await user.click(button("Keep"));

    expect(dialog()).not.toBeNull();
    expect(button("Keep").disabled).toBe(true);
    held.answer(0);
    await flush();
    expect(dialog()).toBeNull();
  });

  it("shows a refusal that comes back late, with Keep and Restore on", async () => {
    const { user, held } = await restoring();
    await user.keyboard("{Escape}");

    held.refuse(0, LEFT);
    await flush();

    expect(inDialog().getByRole("alert").textContent).toBe("The engine left.");
    expect(button("Keep").disabled).toBe(false);
    expect(button("Restore").disabled).toBe(false);
  });

  it("takes the old refusal away when Restore is pressed again, and shows a repeated one as a new alert", async () => {
    const { user, held } = await restoring();
    held.refuse(0, LEFT);
    await flush();

    const first = inDialog().getByRole("alert");

    await user.click(button("Restore"));

    expect(inDialog().queryByRole("alert")).toBeNull();
    held.refuse(1, LEFT);
    await flush();
    const second = inDialog().getByRole("alert");
    expect(second.textContent).toBe("The engine left.");
    expect(second).not.toBe(first);
  });
});
