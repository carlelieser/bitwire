import { fireEvent, render, screen } from "@solidjs/testing-library";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import { DEFAULTS } from "../settings/client";
import { person, settle } from "../testing/user";
import type { Actions, PaletteContext } from "./commands";
import { PaletteHost } from "./PaletteHost";

// jsdom has no layout: a row is 32 tall, a heading 24, the list pads 4 on each side, the panel's other parts are 100.
const ROW = 32;
const HEADING = 24;
const PAD = 4;
const CHROME = 100;

const heightOf = (element: HTMLElement): number => {
  if (element.classList.contains("palette-option")) return ROW;
  if (element.classList.contains("palette-heading")) return HEADING;
  if (element.classList.contains("palette-list")) return parseFloat(element.style.maxHeight) || 0;
  return element.classList.contains("palette") ? CHROME + heightOf(element.querySelector<HTMLElement>(".palette-list") as HTMLElement) : 0;
};

function offsetTopOf(element: HTMLElement): number {
  let top = PAD;
  for (let before = element.previousElementSibling; before !== null; before = before.previousElementSibling) top += heightOf(before as HTMLElement);
  return top;
}

function bound(target: CSSStyleDeclaration, property: string | symbol): unknown {
  const value: unknown = Reflect.get(target, property, target);
  return typeof value === "function" ? value.bind(target) : value;
}

function stubLayout(windowHeight: number): void {
  vi.spyOn(HTMLElement.prototype, "offsetHeight", "get").mockImplementation(function (this: HTMLElement) {
    return heightOf(this);
  });
  vi.spyOn(HTMLElement.prototype, "offsetTop", "get").mockImplementation(function (this: HTMLElement) {
    return offsetTopOf(this);
  });
  const computedStyle = window.getComputedStyle.bind(window);
  vi.spyOn(window, "getComputedStyle").mockImplementation((element: Element, pseudo?: string | null) => {
    const real = computedStyle(element, pseudo);
    const own: Record<string, string> = { maxHeight: "none", paddingBottom: `${PAD}px` };
    const isMeasured = element.classList.contains("palette-list") || element.classList.contains("bw-command");
    if (!isMeasured) return real;
    return new Proxy(real, {
      get: (target, property) => (typeof property === "string" && property in own ? own[property] : bound(target, property)),
    });
  });
  vi.spyOn(window, "innerHeight", "get").mockReturnValue(windowHeight);
}

const actions: Actions = {
  jobAction: () => undefined,
  setSpeedLimit: () => Promise.resolve(),
  showJob: () => undefined,
  showDownload: () => Promise.resolve(),
  showView: () => undefined,
  openSettings: () => Promise.resolve(),
  add: () => undefined,
  searchDownloads: () => undefined,
  findDownloads: () => Promise.resolve([]),
  pauseAll: () => Promise.resolve(),
  resumeAll: () => Promise.resolve(),
  patchSettings: () => undefined,
  restartEngine: () => undefined,
  checkForUpdates: () => Promise.resolve(),
};
const context: PaletteContext = { isDimmed: false, isMac: true, selection: [], queueNames: new Map(), categoryNames: new Map(), counts: null, settings: DEFAULTS, speedLimit: { current: null, presets: [] }, actions, pluginActions: ["One", "Two", "Three", "Four"].map((label) => ({ id: `plugin:${label}`, group: "Plugin actions", label, run: () => undefined })) };

async function openPalette(windowHeight: number, query = ""): Promise<HTMLElement> {
  stubLayout(windowHeight);
  const user = person();
  render(() => <PaletteHost context={() => context} />);
  await user.keyboard("{Meta>}k{/Meta}");
  settle();
  if (query !== "") fireEvent.input(screen.getByRole("combobox"), { target: { value: query } });
  return screen.getByRole("listbox", { name: "Results" });
}

/** The height that holds the first `count` rows and every heading above them, with the list's padding. */
function heightOfFirst(list: HTMLElement, count: number): number {
  const items = [...list.children];
  const last = items.indexOf(screen.getAllByRole("option")[count - 1] as HTMLElement);
  return PAD + items.slice(0, last + 1).reduce((sum, item) => sum + heightOf(item as HTMLElement), 0) + PAD;
}

const headingsAbove = (list: HTMLElement, count: number) => [...list.children].slice(0, [...list.children].indexOf(screen.getAllByRole("option")[count - 1] as HTMLElement)).filter((item) => item.classList.contains("palette-heading")).length;

beforeEach(() => vi.useFakeTimers());
afterEach(() => vi.restoreAllMocks());

describe("the palette's list height (P-76)", () => {
  it("holds 8 whole result rows with the headings above them extra", async () => {
    const list = await openPalette(2_000);

    expect(screen.getAllByRole("option").length).toBeGreaterThan(8);
    expect(headingsAbove(list, 8)).toBeGreaterThan(1);
    expect(list.style.maxHeight).toBe(`${PAD + 8 * ROW + headingsAbove(list, 8) * HEADING + PAD}px`);
  });

  it("ends on a whole row in a window too short for 8", async () => {
    const list = await openPalette(600);
    const limit = (600 * 2) / 3 - CHROME - PAD;

    const height = parseFloat(list.style.maxHeight);
    const rows = screen.getAllByRole("option").map((_, index) => heightOfFirst(list, index + 1) - PAD);
    expect(rows.filter((bottom) => bottom <= limit).length).toBeLessThan(8);
    expect(height - PAD).toBe(Math.max(...rows.filter((bottom) => bottom <= limit)));
  });

  it("shrinks to the rows when fewer than 8 match", async () => {
    const list = await openPalette(2_000, "dark");

    const count = screen.getAllByRole("option").length;
    expect(count).toBeLessThan(8);
    expect(list.style.maxHeight).toBe(`${heightOfFirst(list, count)}px`);
  });
});

describe("the palette's lower-edge shadow (P-76)", () => {
  const scrolled = (list: HTMLElement, top: number) => {
    Object.defineProperty(list, "clientHeight", { configurable: true, value: 300 });
    Object.defineProperty(list, "scrollHeight", { configurable: true, value: 500 });
    list.scrollTop = top;
    fireEvent.scroll(list);
  };

  it("shows while rows lie below, and goes when the list is scrolled to its end", async () => {
    const list = await openPalette(2_000);

    scrolled(list, 0);
    expect(list.dataset.more).toBe("true");
    scrolled(list, 200 - PAD);
    expect(list.dataset.more).toBe("false");
  });
});
