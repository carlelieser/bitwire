import type { Browser } from "webdriverio";
import { press, typeText } from "../../app/ui.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { waitFor } from "../../run/wait.ts";

/** What the command palette shows, read from the window. */
export type PaletteView = {
  role: string;
  controls: string;
  listRole: string;
  isFocused: boolean;
  placeholder: string;
  status: string;
  headings: string[];
  /** Each heading with the rows under it; rows above the first heading are under "". */
  groups: { heading: string; rows: string[] }[];
  isHeadingFirst: boolean;
  rows: string[];
  activeIndex: number;
  visibleRows: number;
  /** Rows the list's edge cuts through. */
  cutRows: number;
  panel: { width: number; top: number; windowHeight: number };
  /** The layer drawn over the window behind the panel: its colour and whether it covers the whole window. */
  scrim: { colour: string; isCovering: boolean; isShown: boolean };
};

/** Runs in the window. Rows are read by role, so a row's text is its label without the shortcut hint. */
function readInWindow(): PaletteView | null {
  const field = document.querySelector<HTMLInputElement>(".palette-input");
  const panel = document.querySelector(".bw-command")?.getBoundingClientRect();
  if (!field || !panel) return null;
  const list = document.getElementById(field.getAttribute("aria-controls") ?? "");
  const scrim = document.querySelector(".bw-sheet-scrim");
  const cover = scrim?.getBoundingClientRect();
  const options = [...document.querySelectorAll('.palette [role="option"]')];
  const box = list?.getBoundingClientRect();
  const groups: { heading: string; rows: string[] }[] = [];
  for (const child of list?.children ?? []) {
    const label = child.querySelector(".palette-label")?.textContent?.trim() ?? child.textContent?.trim() ?? "";
    if (child.getAttribute("role") !== "option") groups.push({ heading: label, rows: [] });
    else (groups.at(-1) ?? groups[groups.push({ heading: "", rows: [] }) - 1])?.rows.push(label);
  }
  const isInside = (row: Element) => box !== undefined && row.getBoundingClientRect().bottom <= box.bottom + 1 && row.getBoundingClientRect().top >= box.top - 1;
  return {
    role: field.getAttribute("role") ?? "",
    controls: field.getAttribute("aria-controls") ?? "",
    listRole: list?.getAttribute("role") ?? "(no such element)",
    isFocused: document.activeElement === field,
    placeholder: field.placeholder,
    status: document.querySelector('.palette [role="status"]')?.textContent?.trim() ?? "(no status element)",
    headings: [...document.querySelectorAll(".palette-heading")].map((heading) => heading.textContent?.trim() ?? ""),
    groups,
    isHeadingFirst: list?.firstElementChild?.getAttribute("role") !== "option",
    rows: options.map((row) => row.querySelector(".palette-label")?.textContent?.trim() ?? row.textContent?.trim() ?? ""),
    activeIndex: options.findIndex((row) => row.id === field.getAttribute("aria-activedescendant")),
    visibleRows: options.filter(isInside).length,
    cutRows: options.filter((row) => !isInside(row) && box !== undefined && row.getBoundingClientRect().top < box.bottom - 1 && row.getBoundingClientRect().bottom > box.top + 1).length,
    panel: { width: Math.round(panel.width), top: Math.round(panel.top), windowHeight: window.innerHeight },
    scrim: { colour: scrim ? getComputedStyle(scrim).backgroundColor : "(no layer)", isCovering: cover !== undefined && cover.width >= window.innerWidth && cover.height >= window.innerHeight, isShown: scrim !== null && getComputedStyle(scrim).visibility === "visible" && Number(getComputedStyle(scrim).opacity) > 0 },
  };
}

export async function isPaletteOpen(browser: Browser): Promise<boolean> {
  return (await browser.execute(readInWindow)) !== null;
}

/** The palette as shown now; fails when it is not open. */
export async function readPalette(browser: Browser): Promise<PaletteView> {
  const view = await browser.execute(readInWindow);
  if (!view) throw new Error("the command palette is not open");
  return view;
}

/** Presses Ctrl+K on the real keyboard and waits for the palette, then for its opening motion to end. */
export async function openPalette(context: ScenarioContext): Promise<PaletteView> {
  const app = await context.launchedApp();
  await press(context.hypervisor, ["ctrl", "k"]);
  await waitFor("the command palette's field", 5_000, async () => ((await isPaletteOpen(app.browser)) ? true : undefined));
  await new Promise((resolve) => setTimeout(resolve, 1_000));
  return readPalette(app.browser);
}

/** Opens the palette, types the query on the real keyboard, and returns the list once it has stopped changing. */
export async function queryPalette(context: ScenarioContext, query: string): Promise<PaletteView> {
  const app = await context.launchedApp();
  await openPalette(context);
  await typeText(context.hypervisor, query);
  let last = "";
  let sameReads = 0;
  // The Downloads group comes from the engine after the commands are listed, so the list must hold still for 1.5 s.
  return waitFor(`the palette's list for "${query}" to hold still for 1.5 s`, 8_000, async () => {
    await new Promise((resolve) => setTimeout(resolve, 500));
    const view = await readPalette(app.browser);
    const now = view.rows.join("|");
    sameReads = now === last ? sameReads + 1 : 0;
    last = now;
    return sameReads >= 3 ? view : undefined;
  });
}

/** Whether the active row's background differs from that of a row that is not active. */
export function isActiveDrawnApart(browser: Browser): Promise<boolean> {
  return browser.execute(() => {
    const rows = [...document.querySelectorAll('.palette [role="option"]')];
    const active = rows.find((row) => row.getAttribute("aria-selected") === "true");
    const other = rows.find((row) => row.getAttribute("aria-selected") !== "true");
    return active !== undefined && other !== undefined && getComputedStyle(active).backgroundColor !== getComputedStyle(other).backgroundColor;
  });
}
