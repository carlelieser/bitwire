import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { flush, listed, openCategories } from "../../testing/categoriesSection";

const dialog = () => screen.queryByRole("alertdialog");
const inDialog = () => within(screen.getByRole("alertdialog"));

/** Holds a call of the engine until the test lets it go (`resolve`, which runs the real call) or refuses it. */
function holdCall<Params, Result>(real: (params: Params) => Promise<Result>) {
  let go: () => void = () => undefined;
  let refuse: (reason: Error) => void = () => undefined;
  const gate = new Promise<void>((resolve, reject) => {
    go = resolve;
    refuse = reject;
  });
  return {
    call: (params: Params) => gate.then(() => real(params)),
    resolve: () => go(),
    reject: (reason: Error) => refuse(reason),
  };
}

/** The person's Audio renamed, so the built-in ones can be restored. */
async function openRenamed() {
  const section = await openCategories();
  await section.engine.settingsPatch({ "categories.user": [{ id: "podcasts", name: "Podcasts", extensions: [] }] });
  await flush();
  return section;
}

describe("Settings Categories: a Remove or Restore question while the engine is asked", () => {
  it("stays open on Esc and Keep during a pending Remove, then closes when the engine has taken it", async () => {
    const { user, engine } = await openCategories();
    const call = holdCall(engine.settingsPatch.bind(engine));
    vi.spyOn(engine, "settingsPatch").mockImplementationOnce(call.call);
    await user.click(screen.getByRole("button", { name: "Remove Fonts" }));
    await flush();
    await user.click(inDialog().getByRole("button", { name: "Remove" }));

    await user.keyboard("{Escape}");
    await user.click(inDialog().getByRole("button", { name: "Keep" }));

    expect(dialog()).not.toBeNull();
    expect((inDialog().getByRole("button", { name: "Keep" }) as HTMLButtonElement).disabled).toBe(true);
    call.resolve();
    await flush();
    expect(dialog()).toBeNull();
  });

  it("shows a refusal that comes back late, and Keep works again after it", async () => {
    const { user, engine } = await openCategories();
    const call = holdCall(engine.settingsPatch.bind(engine));
    vi.spyOn(engine, "settingsPatch").mockImplementationOnce(call.call);
    await user.click(screen.getByRole("button", { name: "Remove Fonts" }));
    await flush();
    await user.click(inDialog().getByRole("button", { name: "Remove" }));
    await user.keyboard("{Escape}");

    call.reject(new Error("The engine left."));
    await flush();

    expect(inDialog().getByRole("alert").textContent).toContain("Fonts was not removed.");
    await user.click(inDialog().getByRole("button", { name: "Keep" }));
    expect(dialog()).toBeNull();
    expect(listed("Your categories")).toContain("Fonts");
  });

  it("stays open on Esc and Keep during a pending Restore, then closes when the engine has taken it", async () => {
    const { user, engine } = await openRenamed();
    const call = holdCall(engine.settingsReset.bind(engine));
    vi.spyOn(engine, "settingsReset").mockImplementationOnce(call.call);
    await user.click(screen.getByRole("button", { name: "Restore built-in categories" }));
    await user.click(inDialog().getByRole("button", { name: "Restore" }));

    await user.keyboard("{Escape}");
    await user.click(inDialog().getByRole("button", { name: "Keep" }));

    expect(dialog()).not.toBeNull();
    call.resolve();
    await flush();
    expect(dialog()).toBeNull();
  });

  it("shows a Restore refusal that comes back late", async () => {
    const { user, engine } = await openRenamed();
    const call = holdCall(engine.settingsReset.bind(engine));
    vi.spyOn(engine, "settingsReset").mockImplementationOnce(call.call);
    await user.click(screen.getByRole("button", { name: "Restore built-in categories" }));
    await user.click(inDialog().getByRole("button", { name: "Restore" }));
    await user.keyboard("{Escape}");

    call.reject(new Error("The engine left."));
    await flush();

    expect(inDialog().getByRole("alert")).toBeTruthy();
  });
});
