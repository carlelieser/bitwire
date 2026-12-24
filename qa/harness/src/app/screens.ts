import type { Hypervisor } from "../hypervisor/hypervisor.ts";
import { waitFor } from "../run/wait.ts";
import type { AppSession } from "./session.ts";
import { press, typeText } from "./ui.ts";

export type Machine = { app: AppSession; hypervisor: Hypervisor };

export type SidebarState = "downloading" | "queued" | "waiting" | "paused" | "completed" | "failed";

const LINKS = "#add-inputs";

/** The count the sidebar shows beside a state. */
export async function sidebarCount(app: AppSession, state: SidebarState): Promise<number> {
  const text = await app.browser.$(`[data-view-key="state:${state}"]`).getText();
  const match = /(\d+)\s*$/.exec(text);
  if (!match) throw new Error(`sidebar ${state} shows no count: ${JSON.stringify(text)}`);
  return Number(match[1]);
}

/** Waits until the sidebar's count for a state reaches `count`. */
export function waitForCount(app: AppSession, state: SidebarState, count: number, boundMs: number): Promise<number> {
  return waitFor(`sidebar ${state} count is ${count}`, boundMs, async () => {
    const shown = await sidebarCount(app, state);
    return shown === count ? shown : undefined;
  });
}

/** Where the guest's window manager draws the Bitwire window's title bar (1440 × 900 framebuffer, GNOME). */
const TITLE_BAR = { x: 720, y: 49 };

/** Waits until the main window shows and its status bar says the engine is connected (FEATURES §F-5.1). */
export function waitForMainWindow(app: AppSession, boundMs: number): Promise<true> {
  return waitFor("main window shown and engine connected", boundMs, () =>
    app.browser.execute(() => document.visibilityState === "visible" && document.body.innerText.includes("Connected ·") ? true : null),
  );
}

/** Gives the app window the OS keyboard focus, as a person clicking its title bar does; waits until it has it. */
export async function focusWindow(machine: Machine, boundMs: number): Promise<void> {
  await waitForMainWindow(machine.app, 30_000);
  await machine.hypervisor.click(TITLE_BAR);
  await waitFor("app window has keyboard focus", boundMs, async () =>
    (await machine.app.browser.execute(() => document.hasFocus())) ? true : undefined,
  );
}

/** Opens the add dialog with Ctrl+N on the real keyboard; resolves whether the links field got focus. */
export async function openAddDialog(machine: Machine, boundMs: number): Promise<boolean> {
  await focusWindow(machine, 5_000);
  await press(machine.hypervisor, ["ctrl", "n"]);
  await waitFor("add dialog's links field shown", boundMs, async () =>
    (await machine.app.browser.$(LINKS).isDisplayed()) ? true : undefined,
  );
  return machine.app.browser.execute(() => document.activeElement?.id === "add-inputs");
}

/** Types links into the add dialog's links field, one per line, on the real keyboard. */
export async function typeLinks(machine: Machine, links: string[]): Promise<void> {
  await machine.app.browser.$(LINKS).click();
  await press(machine.hypervisor, ["ctrl", "a"]);
  await typeText(machine.hypervisor, links.join("\n"));
}

/** Text of the add dialog (the alert dialog sheet holding the links field). */
export async function addDialogText(app: AppSession): Promise<string> {
  return app.browser.execute(() => {
    const dialog = document.getElementById("add-inputs")?.closest('[role="alertdialog"], [role="dialog"]');
    return dialog instanceof HTMLElement ? dialog.innerText : "";
  });
}

/** How many link rows the add dialog lists, and whether any is still being probed. */
export async function addDialogRows(app: AppSession): Promise<{ count: number; isChecking: boolean }> {
  return app.browser.execute(() => {
    const dialog = document.getElementById("add-inputs")?.closest('[role="alertdialog"], [role="dialog"]');
    const count = dialog?.querySelectorAll('input[type="checkbox"][aria-label^="Add "]').length ?? 0;
    return { count, isChecking: dialog instanceof HTMLElement && dialog.innerText.includes("Checking") };
  });
}

/** Clicks the dialog's Download button once it is enabled. */
export async function clickDownload(app: AppSession, boundMs: number): Promise<void> {
  const button = await waitFor("Download button enabled", boundMs, async () => {
    const candidates = await app.browser.$$('button.bw-button[data-variant="primary"]');
    for (const candidate of candidates) {
      const isDownload = (await candidate.getText()).trim() === "Download";
      if (isDownload && (await candidate.isEnabled())) return candidate;
    }
    return undefined;
  });
  await button.click();
}
