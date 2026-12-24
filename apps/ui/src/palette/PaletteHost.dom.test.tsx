import { render, screen } from "@solidjs/testing-library";
import { createSignal, Show } from "solid-js";
import { describe, expect, it } from "vitest";

import { Sheet } from "../components";
import { DEFAULTS } from "../settings/client";
import { person, settle } from "../testing/user";
import type { Actions, PaletteContext } from "./commands";
import { PaletteHost } from "./PaletteHost";

function Host() {
  const [isAdding, setAdding] = createSignal(false);
  const actions: Actions = {
    jobAction: () => undefined,
    setSpeedLimit: () => Promise.resolve(),
    showJob: () => undefined,
    showDownload: () => Promise.resolve(),
    showView: () => undefined,
    openSettings: () => Promise.resolve(),
    add: () => setAdding(true),
    searchDownloads: () => undefined,
    findDownloads: () => Promise.resolve([]),
    pauseAll: () => Promise.resolve(),
    resumeAll: () => Promise.resolve(),
    patchSettings: () => undefined,
    restartEngine: () => undefined,
    checkForUpdates: () => Promise.resolve(),
  };
  const context: PaletteContext = { isDimmed: false, isMac: true, selection: [], queueNames: new Map(), categoryNames: new Map(), counts: null, settings: DEFAULTS, speedLimit: { current: null, presets: [] }, actions };
  return (
    <>
      <button type="button">Download list</button>
      <PaletteHost context={() => context} />
      <Show when={isAdding()}>
        <Sheet title="Add download" isOpen={true} onClose={() => setAdding(false)} footer={<button type="button">Download</button>}>
          <input aria-label="Link" />
        </Sheet>
      </Show>
    </>
  );
}

/** Kobalte marks a dialog opened over another as an alert dialog. */
const openDialogs = () => [...screen.queryAllByRole("dialog"), ...screen.queryAllByRole("alertdialog")];

async function openPalette(user: ReturnType<typeof person>) {
  await user.keyboard("{Meta>}k{/Meta}");
  settle();
}

describe("command palette focus", () => {
  it("returns focus to the control that had it when Esc closes the palette", async () => {
    const user = person();
    render(() => <Host />);
    const list = screen.getByRole("button", { name: "Download list" });
    list.focus();
    await openPalette(user);
    expect(document.activeElement).toBe(screen.getByRole("combobox"));
    await user.keyboard("{Escape}");
    settle();
    expect(openDialogs()).toEqual([]);
    expect(document.activeElement).toBe(list);
  });

  it("gives focus back before a chosen command opens a sheet, so closing the sheet returns it to the same control", async () => {
    const user = person();
    render(() => <Host />);
    const list = screen.getByRole("button", { name: "Download list" });
    list.focus();
    await openPalette(user);
    await user.keyboard("add download{Enter}");
    settle();
    expect(screen.getByRole("alertdialog", { name: "Add download" })).toBeTruthy();
    await user.keyboard("{Escape}");
    settle();
    expect(openDialogs()).toEqual([]);
    expect(document.activeElement).toBe(list);
  });
});
