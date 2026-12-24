import { waitFor } from "../run/wait.ts";
import { focusWindow, type Machine } from "./screens.ts";
import type { AppSession } from "./session.ts";
import { press } from "./ui.ts";

/** One control of a setting's row, as the window exposes it. */
export type ControlView = { kind: string; name: string; value: string; isDisabled: boolean };

/** One setting's row: its label, its controls in order, and every word the row shows. */
export type SettingView = { label: string; controls: ControlView[]; text: string };

/** The settings window's content as a person reads it. */
export type SectionView = { heading: string; settings: SettingView[]; hasRestore: boolean; text: string };

const NAV = 'nav[aria-label="Settings sections"]';

/** Runs in the window: whether this document is the settings window. */
function isSettingsDocument(): boolean {
  return document.querySelector('nav[aria-label="Settings sections"]') !== null;
}

/** The WebDriver handles whose document is the settings window. */
export async function settingsHandles(app: AppSession): Promise<string[]> {
  const found: string[] = [];
  for (const handle of await app.browser.getWindowHandles()) {
    await app.browser.switchToWindow(handle);
    if (await app.browser.execute(isSettingsDocument)) found.push(handle);
  }
  return found;
}

/**
 * Opens Settings with Ctrl+, on the real keyboard from the focused main window, and points WebDriver at the
 * settings window. Returns the main window's handle, to go back with `switchToWindow`.
 */
export async function openSettings(machine: Machine, boundMs: number): Promise<string> {
  const main = await machine.app.browser.getWindowHandle();
  await focusWindow(machine, 5_000);
  await press(machine.hypervisor, ["ctrl", "comma"]);
  const handle = await waitFor("settings window opens", boundMs, async () => (await settingsHandles(machine.app))[0]);
  await machine.app.browser.switchToWindow(handle);
  return main;
}

/** The section list's entries, in order, with the current one marked. */
export async function sectionList(app: AppSession): Promise<{ label: string; isCurrent: boolean }[]> {
  return app.browser.execute((selector) => {
    const buttons = [...document.querySelectorAll(`${selector} button`)];
    return buttons.map((button) => ({ label: button.textContent?.trim() ?? "", isCurrent: button.getAttribute("aria-current") === "page" }));
  }, NAV);
}

/** Runs in the window: the content pane's rows and controls. */
function readSection(): SectionView {
  const content = document.querySelector<HTMLElement>("main.settings-content");
  const nameOf = (element: Element) => {
    const labelled = element.getAttribute("aria-labelledby")?.split(" ").map((id) => document.getElementById(id)?.textContent ?? "").join(" ");
    return (element.getAttribute("aria-label") ?? labelled ?? element.closest("label")?.textContent ?? "").trim();
  };
  const valueOf = (element: Element) => {
    if (element instanceof HTMLSelectElement) return element.selectedOptions[0]?.textContent?.trim() ?? "";
    if (element instanceof HTMLInputElement) return ["checkbox", "radio"].includes(element.type) ? String(element.checked) : element.value;
    return element.getAttribute("aria-checked") ?? element.getAttribute("aria-pressed") ?? element.textContent?.trim() ?? "";
  };
  const kindOf = (element: Element) => element.getAttribute("role") ?? (element instanceof HTMLInputElement ? `input:${element.type}` : element.tagName.toLowerCase());
  const controlsOf = (row: Element) =>
    [...row.querySelectorAll('input, select, textarea, button, [role="switch"], [role="radio"], [role="combobox"]')].map((element) => ({
      kind: kindOf(element),
      name: nameOf(element),
      value: valueOf(element),
      isDisabled: element.matches(":disabled, [aria-disabled='true'], [data-disabled]"),
    }));
  const rows = [...(content?.querySelectorAll(".setting") ?? [])];
  return {
    heading: content?.querySelector("h1, h2")?.textContent?.trim() ?? "",
    settings: rows.map((row) => ({ label: row.querySelector(".setting-label")?.textContent?.trim() ?? "", controls: controlsOf(row), text: (row as HTMLElement).innerText })),
    hasRestore: [...(content?.querySelectorAll("button") ?? [])].some((button) => button.textContent?.trim() === "Restore defaults"),
    text: content?.innerText ?? "",
  };
}

/** The content pane as the settings window shows it now. */
export function sectionView(app: AppSession): Promise<SectionView> {
  return app.browser.execute(readSection);
}

/** Chooses a section by clicking its entry in the section list; resolves with the content it then shows. */
export async function chooseSection(machine: Machine, label: string, boundMs: number): Promise<SectionView> {
  const button = await machine.app.browser.$(NAV).$(`.//button[normalize-space(.)="${label}"]`);
  await button.click();
  await waitFor(`section ${label} is current`, boundMs, async () =>
    (await sectionList(machine.app)).some((entry) => entry.label === label && entry.isCurrent) ? true : undefined,
  );
  return sectionView(machine.app);
}

/** The row with this label, or undefined when the section has none. */
export function settingOf(view: SectionView, label: string): SettingView | undefined {
  return view.settings.find((setting) => setting.label === label);
}
