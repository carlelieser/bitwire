import { addDialogRows, addDialogText, clickDownload, openAddDialog, typeLinks } from "../../app/screens.ts";
import type { AppSession } from "../../app/session.ts";
import { press, withText } from "../../app/ui.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { waitFor } from "../../run/wait.ts";

type Browser = WebdriverIO.Browser;

export type ConfirmDialog = {
  title: string;
  body: string;
  checks: { label: string; isChecked: boolean }[];
  buttons: string[];
  focused: string;
};

/** The app under test and the guest's real input, for steps that use both. */
export async function machineOf(context: ScenarioContext) {
  return { app: await context.launchedApp(), hypervisor: context.hypervisor };
}

/**
 * Opens the add dialog with Ctrl+N, types the links on the real keyboard, and waits until every row is probed
 * (no row says "Checking…"). Returns whether the links field had focus and the dialog's text then.
 */
export async function openAndType(context: ScenarioContext, links: string[], boundMs = 5_000) {
  const machine = await machineOf(context);
  const isFocused = await openAddDialog(machine, 2_000);
  await typeLinks(machine, links);
  await waitForProbed(machine.app, boundMs);
  const dialog = await addDialogText(machine.app);
  return { isFocused, dialog };
}

/** Waits until the add dialog lists rows and none is still "Checking…". */
export function waitForProbed(app: AppSession, boundMs: number): Promise<true> {
  return waitFor("every row probed", boundMs, async () => {
    const rows = await addDialogRows(app);
    return rows.count > 0 && !rows.isChecking ? true : undefined;
  });
}

/**
 * Waits until the add dialog's text is the same in two reads 500 ms apart: lines such as "Will save as" arrive after
 * the probe, and a click while the dialog re-lays out can land on nothing (seen in the soak, 2 clicks in 100).
 */
export function waitForSteadyDialog(app: AppSession, boundMs: number): Promise<true> {
  let last = "";
  return waitFor("add dialog steady for 500 ms", boundMs, async () => {
    await new Promise((resolve) => setTimeout(resolve, 500));
    const now = await addDialogText(app);
    const isSteady = now === last;
    last = now;
    return isSteady ? true : undefined;
  });
}

/** Adds links through the dialog and presses Download; returns what the dialog showed before. */
export async function addThroughDialog(context: ScenarioContext, links: string[], label: string) {
  const typed = await openAndType(context, links);
  const app = await context.launchedApp();
  await waitForSteadyDialog(app, 5_000);
  const shots = await context.evidence.step(`${label}-dialog`, app);
  await clickDownload(app, 5_000);
  await waitForGone(app.browser, "#add-inputs", 5_000);
  return { ...typed, shots };
}

/** Waits until no element matches the selector. */
export function waitForGone(browser: Browser, selector: string, boundMs: number): Promise<true> {
  return waitFor(`${selector} gone`, boundMs, async () => ((await browser.$(selector).isExisting()) ? undefined : true));
}

/** Reads the open confirmation dialog (`.bw-confirm`), or waits for one up to the bound. */
export function readConfirm(browser: Browser, boundMs: number): Promise<ConfirmDialog> {
  return waitFor("confirmation dialog shown", boundMs, () =>
    browser.execute(() => {
      const dialog = document.querySelector(".bw-confirm");
      if (!(dialog instanceof HTMLElement)) return undefined;
      const text = (selector: string) => (dialog.querySelector(selector) as HTMLElement | null)?.innerText.trim() ?? "";
      const checks = [...dialog.querySelectorAll(".bw-checkbox")].map((box) => ({
        label: (box.querySelector("label") as HTMLElement | null)?.innerText.trim() ?? "",
        isChecked: (box.querySelector("input") as HTMLInputElement | null)?.checked ?? false,
      }));
      const buttons = [...dialog.querySelectorAll(".bw-confirm-buttons button")].map((b) => (b as HTMLElement).innerText.trim());
      const focused = document.activeElement instanceof HTMLElement ? document.activeElement.innerText.trim() : "";
      return { title: text(".bw-confirm-title"), body: text(".bw-confirm-body"), checks, buttons, focused };
    }),
  );
}

export function describeConfirm(dialog: ConfirmDialog): string {
  const checks = dialog.checks.map((check) => `[${check.isChecked ? "x" : " "}] ${check.label}`).join("; ");
  return `title: ${dialog.title}\nbody: ${dialog.body}\nchecks: ${checks}\nbuttons: ${dialog.buttons.join(" / ")}\nfocused: ${dialog.focused}`;
}

/** Clicks a button of the open confirmation dialog by its label. */
export async function clickConfirmButton(browser: Browser, label: string): Promise<void> {
  await browser.$(".bw-confirm").$(`button=${label}`).click();
}

/** Ticks or unticks a checkbox of the open confirmation dialog by its label. */
export async function setConfirmCheck(browser: Browser, label: string, isOn: boolean): Promise<void> {
  const dialog = (await readConfirm(browser, 0)).checks.find((check) => check.label === label);
  if (!dialog) throw new Error(`the dialog has no "${label}" checkbox`);
  if (dialog.isChecked !== isOn) await browser.$(".bw-confirm").$(`label=${label}`).click();
}

/** Waits for a toast and returns its text with its action buttons. */
export function waitForToast(browser: Browser, boundMs: number): Promise<string> {
  return waitFor("toast shown", boundMs, async () => {
    const text = await browser.execute(() => (document.querySelector(".bw-toast-host") as HTMLElement | null)?.innerText.trim() ?? "");
    return text || undefined;
  });
}

export async function clickToastAction(browser: Browser, label: string): Promise<void> {
  await browser.$(".bw-toast-host").$(`button=${label}`).click();
}

/** Opens the context menu of a row with Shift+F10 on the real keyboard and chooses the item. */
export async function chooseFromRowMenu(context: ScenarioContext, row: WebdriverIO.Element, item: string) {
  await row.click();
  await press(context.hypervisor, ["shift", "f10"]);
  const menuItem = await waitFor(`row menu offers ${item}`, 2_000, async () => {
    const menu = await context.launchedApp().then((app) => app.browser.$('[role="menu"]'));
    const candidate = await withText(menu, item, "menuitem");
    return (await candidate.isExisting()) ? candidate : undefined;
  });
  await menuItem.click();
}

/**
 * Shows a hidden job-list column through the header's menu (FEATURES §F-5.1 Columns): Shift+F10 on the real
 * keyboard with the first column's title focused (WebDriver's right-click does not raise the window's contextmenu).
 */
export async function showColumn(context: ScenarioContext, label: string): Promise<void> {
  const app = await context.launchedApp();
  const isFocused = await app.browser.execute(() => {
    const title = document.querySelector<HTMLElement>('[role="columnheader"] button');
    title?.focus();
    return title !== null && document.activeElement === title;
  });
  if (!isFocused) throw new Error("the first column title did not take the focus, so Shift+F10 was not pressed");
  await press(context.hypervisor, ["shift", "f10"]);
  const item = await waitFor(`header menu lists ${label}`, 2_000, async () => {
    const candidate = await withText(await app.browser.$('[role="menu"]'), label, "menuitem");
    return (await candidate.isExisting()) ? candidate : undefined;
  });
  await item.click();
  if (await app.browser.$('[role="menu"]').isExisting()) await press(context.hypervisor, ["esc"]);
}
