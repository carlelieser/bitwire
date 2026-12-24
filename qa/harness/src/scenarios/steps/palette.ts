import type { Browser } from "webdriverio";
import { press } from "../../app/ui.ts";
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
  rows: string[];
  activeIndex: number;
  visibleRows: number;
  panel: { width: number; top: number; windowHeight: number };
};

/** Runs in the window. Rows are read by role, so a row's text is its label without the shortcut hint. */
function readInWindow(): PaletteView | null {
  const field = document.querySelector<HTMLInputElement>(".palette-input");
  const panel = document.querySelector(".bw-command")?.getBoundingClientRect();
  if (!field || !panel) return null;
  const list = document.getElementById(field.getAttribute("aria-controls") ?? "");
  const options = [...document.querySelectorAll('.palette [role="option"]')];
  const box = list?.getBoundingClientRect();
  const isInside = (row: Element) => box !== undefined && row.getBoundingClientRect().bottom <= box.bottom + 1 && row.getBoundingClientRect().top >= box.top - 1;
  return {
    role: field.getAttribute("role") ?? "",
    controls: field.getAttribute("aria-controls") ?? "",
    listRole: list?.getAttribute("role") ?? "(no such element)",
    isFocused: document.activeElement === field,
    placeholder: field.placeholder,
    status: document.querySelector('.palette [role="status"]')?.textContent?.trim() ?? "(no status element)",
    headings: [...document.querySelectorAll(".palette-heading")].map((heading) => heading.textContent?.trim() ?? ""),
    rows: options.map((row) => row.querySelector(".palette-label")?.textContent?.trim() ?? row.textContent?.trim() ?? ""),
    activeIndex: options.findIndex((row) => row.id === field.getAttribute("aria-activedescendant")),
    visibleRows: options.filter(isInside).length,
    panel: { width: Math.round(panel.width), top: Math.round(panel.top), windowHeight: window.innerHeight },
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

/** Whether the active row's background differs from that of a row that is not active. */
export function isActiveDrawnApart(browser: Browser): Promise<boolean> {
  return browser.execute(() => {
    const rows = [...document.querySelectorAll('.palette [role="option"]')];
    const active = rows.find((row) => row.getAttribute("aria-selected") === "true");
    const other = rows.find((row) => row.getAttribute("aria-selected") !== "true");
    return active !== undefined && other !== undefined && getComputedStyle(active).backgroundColor !== getComputedStyle(other).backgroundColor;
  });
}
