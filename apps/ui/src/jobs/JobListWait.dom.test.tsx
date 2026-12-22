// Select-all and End may wait for ids not read yet: the list shows it is
// busy, and any key or click ends the wait, so nothing acts on the selection
// from before it (FEATURES §5 "Selection and keyboard").

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const grid = () => screen.getByRole("grid", { name: "Downloads" });
const selected = () => within(grid()).queryAllByRole("row", { selected: true }).map((row) => row.getAttribute("aria-rowindex"));
const isBusy = () => grid().getAttribute("aria-busy") === "true" && document.querySelector(".search-field[data-busy]") !== null;

/** The many-jobs scenario, every page of ids after the first held until `release`. */
async function mountHeld() {
  let release = () => undefined as void;
  const held = new Promise<void>((resolve) => (release = resolve));
  const mounted = await mountMainWindow(SCENARIOS["many-jobs"], (engine) => {
    const real = engine.jobList;
    engine.jobList = async (params = {}) => (params.cursor === undefined ? real(params) : held.then(() => real(params)));
  });
  return { ...mounted, release };
}

describe("a key that waits for ids", () => {
  it("shows the list busy, and ends without acting for any key, Escape, or a click", async () => {
    const { release } = await mountHeld();
    const user = person();
    await user.click(grid().querySelector('[aria-rowindex="2"] .file-name') as HTMLElement);
    expect(selected()).toEqual(["2"]);

    await user.keyboard("{Control>}a{/Control}");
    expect(isBusy()).toBe(true);
    await user.keyboard("{Delete}");
    expect(isBusy()).toBe(false);
    expect(screen.queryByRole("alertdialog")).toBeNull();

    await user.keyboard("{End}");
    expect(isBusy()).toBe(true);
    await user.keyboard("{Escape}");
    expect(isBusy()).toBe(false);

    await user.keyboard("{Control>}a{/Control}");
    await user.pointer({ keys: "[MouseLeft]", target: grid() });
    expect(isBusy()).toBe(false);

    release();
    await settleReads();
    await settleReads();
    expect(selected()).toEqual(["2"]);
  });

  it("keeps the key that ends the wait from the window's shortcuts, but lets Tab move the focus", async () => {
    await mountHeld();
    const user = person();
    const heard: string[] = [];
    const listen = (event: KeyboardEvent) => void heard.push(event.key);
    document.addEventListener("keydown", listen);
    grid().focus();

    for (const shortcut of ["f", "k", ",", "z"]) {
      await user.keyboard("{Control>}a{/Control}");
      expect(isBusy()).toBe(true);
      await user.keyboard(`{Control>}${shortcut}{/Control}`);
      expect(isBusy()).toBe(false);
    }
    expect(document.activeElement).toBe(grid());
    expect(screen.queryByRole("combobox", { name: "Command palette" })).toBeNull();
    await user.keyboard("{Control>}a{/Control}");
    await user.tab();
    document.removeEventListener("keydown", listen);

    expect(isBusy()).toBe(false);
    expect(document.activeElement).not.toBe(grid());
    expect(heard.filter((key) => key !== "Control" && key !== "a")).toEqual(["Tab"]);
  });
});
