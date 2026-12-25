// Reads the main window's detail pane (FEATURES §5 "Detail pane") as a person sees it.
// Each reader runs inside the window, so it stays self-contained.

import type { AppSession } from "./session.ts";

export type PaneHeader = { name: string; state: string; buttons: string[] };
export type PaneTab = { label: string; isSelected: boolean };
export type PaneView = { isShown: boolean; width: number; isRightOfList: boolean; header: PaneHeader; tabs: PaneTab[]; isFocusInside: boolean };
export type DetailItem = { label: string; text: string; buttons: string[] };
export type SegmentView = { label: string; cells: Record<string, number> };
export type OverviewView = { progress: string[]; segments: SegmentView | undefined; details: DetailItem[] };
export type LogLine = { time: string; message: string };

/** Runs in the window: the pane's frame, header and tabs. */
function readPaneInWindow(): PaneView {
  const pane = document.querySelector<HTMLElement>('aside.detail-pane[aria-label="Details"]');
  const list = document.querySelector<HTMLElement>('[role="grid"][aria-label="Downloads"]');
  const text = (selector: string) => pane?.querySelector<HTMLElement>(selector)?.innerText.trim() ?? "";
  const header = pane?.querySelector(".detail-header");
  const buttons = [...(header?.querySelectorAll("button") ?? [])].map((button) => button.getAttribute("aria-label") ?? button.innerText.trim());
  const tabs = [...(pane?.querySelectorAll('[role="tab"]') ?? [])].map((tab) => ({ label: (tab as HTMLElement).innerText.trim(), isSelected: tab.getAttribute("aria-selected") === "true" }));
  const paneBox = pane?.getBoundingClientRect();
  const listBox = list?.getBoundingClientRect();
  return {
    isShown: Boolean(pane && pane.offsetWidth > 0),
    width: Math.round(paneBox?.width ?? 0),
    isRightOfList: Boolean(paneBox && listBox && paneBox.left >= listBox.right - 1),
    header: { name: text(".detail-title h2"), state: text(".detail-title p"), buttons },
    tabs,
    isFocusInside: Boolean(pane?.contains(document.activeElement)),
  };
}

/** Runs in the window: the Overview tab's progress lines, segment map, and details list. */
function readOverviewInWindow(): OverviewView {
  const panel = document.querySelector<HTMLElement>('aside.detail-pane [role="tabpanel"]');
  const progress = [...(panel?.querySelectorAll<HTMLElement>(".detail-progress") ?? [])].map((line) => line.innerText.replace(/\s+/g, " ").trim());
  const map = panel?.querySelector<HTMLElement>('[role="img"]');
  const cells: Record<string, number> = {};
  for (const cell of map?.querySelectorAll<HTMLElement>("[data-status]") ?? []) {
    const status = cell.dataset["status"] ?? "?";
    cells[status] = (cells[status] ?? 0) + 1;
  }
  const details = [...(panel?.querySelectorAll<HTMLElement>(".detail-list dt") ?? [])].map((term) => {
    const value = term.nextElementSibling as HTMLElement | null;
    const buttons = [...(value?.querySelectorAll("button") ?? [])].map((button) => button.innerText.trim());
    return { label: term.innerText.trim(), text: value?.innerText.replace(/\s+/g, " ").trim() ?? "", buttons };
  });
  return { progress, segments: map ? { label: map.getAttribute("aria-label") ?? "", cells } : undefined, details };
}

/** Runs in the window: the selected tab's text, its log entries, and its label/value rows. */
function readPanelInWindow(): { text: string; log: LogLine[]; rows: DetailItem[] } {
  const panel = document.querySelector<HTMLElement>('aside.detail-pane [role="tabpanel"]');
  const log = [...(panel?.querySelectorAll<HTMLElement>(".log-entry") ?? [])].map((entry) => {
    const message = entry.querySelector<HTMLElement>(".log-message")?.cloneNode(true) as HTMLElement | undefined;
    message?.querySelector(".log-level-word")?.remove();
    return { time: entry.querySelector<HTMLElement>(".log-time")?.innerText.trim() ?? "", message: message?.textContent?.trim() ?? "" };
  });
  const rows = [...(panel?.querySelectorAll<HTMLElement>("dt") ?? [])].map((term) => ({ label: term.innerText.trim(), text: (term.nextElementSibling as HTMLElement | null)?.innerText.replace(/\s+/g, " ").trim() ?? "", buttons: [] }));
  return { text: panel?.innerText.trim() ?? "", log, rows };
}

/** Runs in the window: whether focus is on the job row with this file name (the grid's active row, or the row itself). */
function isRowFocusedInWindow(fileName: string): boolean {
  const focused = document.activeElement;
  const active = focused?.getAttribute("aria-activedescendant");
  const row = active ? document.getElementById(active) : focused?.closest(".job-row");
  return Boolean(row?.querySelector(`[title="${CSS.escape(fileName)}"]`));
}

export const readPane = (app: AppSession): Promise<PaneView> => app.browser.execute(readPaneInWindow);
export const readOverview = (app: AppSession): Promise<OverviewView> => app.browser.execute(readOverviewInWindow);
export const readPanel = (app: AppSession) => app.browser.execute(readPanelInWindow);
export const isRowFocused = (app: AppSession, fileName: string): Promise<boolean> => app.browser.execute(isRowFocusedInWindow, fileName);

/** Clicks the pane's tab with this label. */
export async function chooseTab(app: AppSession, label: string): Promise<void> {
  await app.browser.$(`//aside[@aria-label="Details"]//*[@role="tab"][normalize-space(.)="${label}"]`).click();
}

/** One line per item, for a report. */
export function describeItems(items: readonly DetailItem[]): string {
  return items.map((item) => `${item.label}: ${item.text}${item.buttons.length ? ` [${item.buttons.join(", ")}]` : ""}`).join("\n") || "(none)";
}
