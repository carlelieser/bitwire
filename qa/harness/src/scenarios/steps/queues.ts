// The sidebar's Queues group, its sheet, and its menu (FEATURES §5 Sidebar, item 3), read and used as a person does.

import type { Machine } from "../../app/screens.ts";
import type { AppSession } from "../../app/session.ts";
import { press, typeText, withText } from "../../app/ui.ts";
import type { JobView } from "../../guest/engine.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { waitFor } from "../../run/wait.ts";

export type QueueSheet = { title: string; name: string; concurrency: string; nameMessage: string; concurrencyMessage: string; isSaveEnabled: boolean; text: string };
export type SidebarQueue = { name: string; count: string; isFocused: boolean };

/** Runs in the window: the open queue sheet. */
function readSheetInWindow(): QueueSheet {
  const sheet = document.querySelector<HTMLElement>(".bw-sheet");
  const textOf = (id: string) => document.getElementById(id)?.textContent?.trim() ?? "";
  const valueOf = (id: string) => (document.getElementById(id) as HTMLInputElement | null)?.value ?? "";
  const save = [...(sheet?.querySelectorAll<HTMLButtonElement>(".bw-sheet-footer button") ?? [])].find((button) => button.dataset["variant"] === "primary");
  return {
    title: sheet?.querySelector(".bw-sheet-title")?.textContent?.trim() ?? "",
    name: valueOf("queue-name"),
    // The stepper's field is named by aria-label (its <label for> names no element).
    concurrency: (sheet?.querySelector<HTMLInputElement>('input[aria-label="Downloads at once"]')?.value ?? ""),
    nameMessage: textOf("queue-name-message"),
    concurrencyMessage: textOf("queue-concurrency-message"),
    isSaveEnabled: save !== undefined && !save.disabled,
    text: sheet?.innerText.trim() ?? "",
  };
}

/** Runs in the window: the Queues group's items in order, and which has the focus ("+" reads as "New queue"). */
function readQueuesInWindow(): { items: SidebarQueue[]; focused: string } {
  const items = [...document.querySelectorAll<HTMLElement>(".sidebar [data-queue-id]")].map((item) => ({
    name: item.querySelector(".sidebar-label")?.textContent?.trim() ?? "",
    count: item.querySelector(".sidebar-count")?.textContent?.trim() ?? "",
    isFocused: document.activeElement === item,
  }));
  const active = document.activeElement as HTMLElement | null;
  return { items, focused: active?.getAttribute("aria-label") ?? active?.querySelector(".sidebar-label")?.textContent?.trim() ?? active?.tagName ?? "" };
}

/** Runs in the window: the job list's row ids, top to bottom. */
function rowIdsInWindow(): string[] {
  return [...document.querySelectorAll<HTMLElement>('[role="grid"][aria-label="Downloads"] .job-row')].map((row) => row.id.replace(/^job-/, ""));
}

export const CONCURRENCY_FIELD = '.bw-sheet input[aria-label="Downloads at once"]';
export const queueSheet = (app: AppSession): Promise<QueueSheet> => app.browser.execute(readSheetInWindow);
export const sidebarQueues = (app: AppSession) => app.browser.execute(readQueuesInWindow);
export const rowIds = (app: AppSession): Promise<string[]> => app.browser.execute(rowIdsInWindow);
export const queueItem = (app: AppSession, name: string) => app.browser.$(`//*[contains(@class,"sidebar")]//button[@data-queue-id][.//*[@class="sidebar-label" and normalize-space(.)="${name}"]]`);

/** Waits until the sheet satisfies the test; returns the sheet either way. */
export function sheetWhen(app: AppSession, test: (sheet: QueueSheet) => boolean, boundMs = 2_000): Promise<QueueSheet> {
  return waitFor("the queue sheet", boundMs, async () => {
    const sheet = await queueSheet(app);
    return test(sheet) ? sheet : undefined;
  }).catch(() => queueSheet(app));
}

/** Opens a menu with Shift+F10 on the real keyboard (the element focused first) and chooses its items in turn (a submenu after its parent). */
export async function chooseFromMenu(context: ScenarioContext, target: WebdriverIO.Element, items: string[]): Promise<void> {
  await target.click();
  await press(context.hypervisor, ["shift", "f10"]);
  const app = await context.launchedApp();
  for (const item of items) {
    const entry = await waitFor(`menu offers ${item}`, 2_000, async () => {
      for (const menu of await app.browser.$$('[role="menu"]')) {
        const candidate = await withText(menu, item, "menuitem");
        if (await candidate.isExisting()) return candidate;
      }
      return undefined;
    });
    await entry.click();
  }
}

/** The labels of the menu that opens on the target, then closes it with Esc. */
export async function menuLabels(context: ScenarioContext, target: WebdriverIO.Element): Promise<string[]> {
  await target.click();
  await press(context.hypervisor, ["shift", "f10"]);
  const app = await context.launchedApp();
  const labels = await waitFor("a menu", 2_000, async () => {
    const shown = await app.browser.execute(() => [...document.querySelectorAll<HTMLElement>('[role="menu"] [role="menuitem"]')].map((item) => item.innerText.trim()));
    return shown.length ? shown : undefined;
  }).catch(() => [] as string[]);
  await press(context.hypervisor, ["esc"]);
  return labels;
}

/** Selects all, then types over the field on the real keyboard. */
export async function typeOverField(machine: Machine, selector: string, text: string): Promise<void> {
  await machine.app.browser.$(selector).click();
  await press(machine.hypervisor, ["ctrl", "a"]);
  await press(machine.hypervisor, ["backspace"]);
  if (text !== "") await typeText(machine.hypervisor, text);
}

/** One line per job: its link's query, state, and why it is paused, for a report. */
export function describeJobs(jobs: readonly JobView[]): string {
  return jobs.map((job) => `${job.input.split("?")[1] ?? job.input} ${job.state}${job["pausedReason"] ? ` (${String(job["pausedReason"])})` : ""} queue ${String(job["queue"] ?? "?").slice(-6)}`).join("\n");
}
