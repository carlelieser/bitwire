import { focusWindow, openAddDialog, waitForMainWindow } from "../app/screens.ts";
import { press, typeText } from "../app/ui.ts";
import type { Scenario, ScenarioContext } from "../run/context.ts";
import type { CheckSpec } from "../run/recorder.ts";
import { waitFor } from "../run/wait.ts";
import { machineOf, waitForGone } from "./steps/dialogs.ts";
import { isActiveDrawnApart, isPaletteOpen, openPalette, readPalette, type PaletteView } from "./steps/palette.ts";

const spec = (id: string, docRefs: string[], expected: string, severityIfFail: CheckSpec["severityIfFail"]) => ({ id, docRefs, expected, severityIfFail });

const TABLE = "FEATURES §F-5.1 Command palette";
const OPENED = `${TABLE}, Opened by: "\`⌘/Ctrl+K\`"`;
const PLACEHOLDER = `${TABLE}, Placeholder: "Type a command or search downloads"`;
const KEYBOARD = `${TABLE}, Keyboard: "\`↑/↓\` move, \`Enter\` runs and closes, \`Esc\` closes"`;
const FOCUS = `${TABLE}, Focus: "Closing it, by \`Esc\` or by running an item, returns focus to the control that had it when it opened"`;
const ARIA = `${TABLE}, Accessibility: "ARIA combobox with listbox; result count announced"`;
const EMPTY = `${TABLE}: "An empty query lists the 5 most recent commands, then **Commands**."`;
const COMMANDS = `${TABLE}: "**Commands** (Add download, Pause all or Resume all, Set speed limit to Unlimited or each preset, Theme System/Light/Dark, Density, Restart engine, Check for updates)"`;
const LISTED = `${TABLE}: "**Pause all** is listed while any job is running or waiting, **Resume all** while any is paused, and neither while the engine is away. The current theme and density are not offered again. \`⌘/Ctrl+K\` while the palette is open closes it, and while a sheet or dialog is open it does nothing."`;
const FORM = `${TABLE}, Form, as P-76 rules it: "Floating panel over a dimmed main window, 560 pt wide, its top at one third of the window height; search field and up to 8 whole result rows, group headings not counted, then the list scrolls, ending on a whole row with a shadow at its lower edge when there is more; in a window too short for 8, as many whole rows as fit"`;

const PAL1 = {
  open: spec("1.1", [OPENED, PLACEHOLDER], "Ctrl+K with the list's search field focused opens the palette with its field focused and the placeholder Type a command or search downloads", "S2"),
  aria: spec("1.2", [ARIA], "the field has role combobox and controls an element with role listbox; an element with role status gives the result count", "S3"),
  list: spec("1.3", [EMPTY, COMMANDS, LISTED], "with a fresh profile (no command run yet, no download, no plugin action), the list is one group, Commands: Add download, Set speed limit to 1, 5 and 10 MB/s, the two themes and the density not in effect, Restart engine, Check for updates; not Pause all, Resume all, the limit, theme or density in effect", "S3"),
  form: spec("1.4", [FORM], "the panel is 560 px wide with its top at one third of the window's height, with 9 results 8 rows are wholly visible and none is cut by the list's edge; a layer that is not transparent covers the whole window behind the panel (its colour is recorded). Not measured: the shadow at the list's lower edge", "S3"),
  move: spec("2.1", [KEYBOARD], "Down twice then Up once leaves the active row one below where it began, and the active row is drawn apart from the others", "S3"),
  close: spec("3.1", [KEYBOARD, FOCUS], "Esc closes the palette and the next typed key lands in the list's search field", "S2"),
  toggle: spec("4.1", [LISTED], "Ctrl+K while the palette is open closes it", "S3"),
  blocked: spec("5.1", [LISTED], "Ctrl+K while the add dialog is open opens nothing", "S3"),
};

const WANTED = ["Add download", "Set speed limit to 1 MB/s", "Set speed limit to 5 MB/s", "Set speed limit to 10 MB/s", "Theme: Light", "Theme: Dark", "Restart engine", "Check for updates"];
const UNWANTED = ["Pause all", "Resume all", "Set speed limit to Unlimited", "Theme: System"];
const SEARCH = ".search-input";

const describe = (view: PaletteView) =>
  `field: role=${view.role} controls=${view.controls} (that element's role: ${view.listRole}) focused=${view.isFocused} placeholder="${view.placeholder}"\nstatus: "${view.status}"\nheadings: ${view.headings.join(" | ") || "(none)"}\nrows (${view.rows.length}, ${view.visibleRows} wholly visible, ${view.cutRows} cut): ${view.rows.join(" | ")}\nactive row: ${view.activeIndex} "${view.rows[view.activeIndex] ?? ""}"\npanel: ${view.panel.width} px wide, top at ${view.panel.top} px of a ${view.panel.windowHeight} px window\nlayer over the window: ${view.scrim.colour}, covering the whole window: ${view.scrim.isCovering}, visible with opacity above 0: ${view.scrim.isShown}`;

/** Whether the Commands list holds what the spec names for a fresh profile, and what is wrong if not. */
function listFaults(view: PaletteView): string[] {
  const densities = view.rows.filter((row) => row.startsWith("Density: "));
  return [
    ...WANTED.filter((label) => !view.rows.includes(label)).map((label) => `missing: ${label}`),
    ...UNWANTED.filter((label) => view.rows.includes(label)).map((label) => `listed though not expected: ${label}`),
    ...(densities.length === 1 ? [] : [`density rows: ${densities.join(", ") || "none"} (one expected, the density not in effect)`]),
    ...(view.headings.join("|") === "Commands" ? [] : [`headings are ${view.headings.join(", ") || "none"}, not Commands alone`]),
  ];
}

/** Whether a layer that is not fully transparent covers the whole window behind the panel. */
const isDimming = (view: PaletteView) => view.scrim.isCovering && view.scrim.isShown && /rgba?\(/.test(view.scrim.colour) && !/,\s*0\)$/.test(view.scrim.colour) && view.scrim.colour !== "transparent";

function formFaults(view: PaletteView): string[] {
  const third = view.panel.windowHeight / 3;
  return [
    ...(Math.abs(view.panel.width - 560) <= 1 ? [] : [`width ${view.panel.width} px, not 560`]),
    ...(Math.abs(view.panel.top - third) <= 2 ? [] : [`top at ${view.panel.top} px; a third of the window is ${third.toFixed(1)} px`]),
    ...(view.visibleRows === Math.min(view.rows.length, 8) ? [] : [`${view.visibleRows} of ${view.rows.length} rows are wholly visible; ${Math.min(view.rows.length, 8)} expected`]),
    ...(isDimming(view) ? [] : [`the layer over the window is ${view.scrim.colour}, covering the window: ${view.scrim.isCovering}`]),
    ...(view.cutRows === 0 ? [] : [`${view.cutRows} row is cut by the list's edge`]),
  ];
}

/** Step 1: opens the palette from the search field and judges what it shows. */
async function opened(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await (await app.browser.$(SEARCH)).click();
  const view = await openPalette(context);
  const evidence = await context.evidence.step("step1-open", app);
  const observed = describe(view);
  context.record.verify(PAL1.open, { isMet: view.isFocused && view.placeholder === "Type a command or search downloads", observed, evidence });
  context.record.verify(PAL1.aria, { isMet: view.role === "combobox" && view.listRole === "listbox" && /\d+ results?/.test(view.status), observed, evidence });
  const faults = listFaults(view);
  context.record.verify(PAL1.list, { isMet: faults.length === 0, observed: `${faults.join("\n") || "nothing missing, nothing extra"}\n${observed}`, evidence });
  const form = formFaults(view);
  context.record.verify(PAL1.form, { isMet: form.length === 0, observed: `${form.join("\n") || "as documented"}\n${observed}`, evidence });
}

/** Step 2: moves the active row with the arrow keys. */
async function moved(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  const seen = [(await readPalette(app.browser)).activeIndex];
  for (const key of ["down", "down", "up"]) {
    const before = seen.at(-1);
    await press(context.hypervisor, [key]);
    seen.push(await waitFor(`the active row to change after ${key}`, 2_000, async () => (await readPalette(app.browser).then((view) => (view.activeIndex === before ? undefined : view.activeIndex)))));
  }
  const isApart = await isActiveDrawnApart(app.browser);
  const isMet = seen[3] === (seen[0] ?? 0) + 1 && seen[2] === (seen[0] ?? 0) + 2 && isApart;
  context.record.verify(PAL1.move, { isMet, observed: `active row index at open, after Down, Down, Up: ${seen.join(", ")}\nthe active row's background differs from another row's: ${isApart}`, evidence: await context.evidence.step("step2-moved", app) });
}

/** Steps 3 and 4: Esc gives the focus back; a second Ctrl+K closes. */
async function closed(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  await press(context.hypervisor, ["esc"]);
  const isGone = await waitForGone(app.browser, ".palette", 2_000).then(() => true, () => false);
  await typeText(context.hypervisor, "q");
  const held = await app.browser.execute((selector) => ({ value: (document.querySelector(selector) as HTMLInputElement | null)?.value ?? "(no field)", isFocused: document.activeElement === document.querySelector(selector) }), SEARCH);
  context.record.verify(PAL1.close, { isMet: isGone && held.value === "q" && held.isFocused, observed: `palette gone within 2 s: ${isGone}\nafter typing q: the search field holds "${held.value}", focused=${held.isFocused}`, evidence: await context.evidence.step("step3-closed", app) });
  await openPalette(context);
  await press(context.hypervisor, ["ctrl", "k"]);
  const isToggled = await waitForGone(app.browser, ".palette", 2_000).then(() => true, () => false);
  context.record.verify(PAL1.toggle, { isMet: isToggled, observed: `palette gone within 2 s of the second Ctrl+K: ${isToggled}`, evidence: await context.evidence.step("step4-toggled", app) });
}

/** Step 5: Ctrl+K does nothing over the add dialog. */
async function blocked(context: ScenarioContext): Promise<void> {
  const app = await context.launchedApp();
  const hasField = await openAddDialog(await machineOf(context), 5_000);
  await press(context.hypervisor, ["ctrl", "k"]);
  await new Promise((resolve) => setTimeout(resolve, 1_500));
  const isOpen = await isPaletteOpen(app.browser);
  const isDialogShown = await app.browser.$("#add-inputs").isDisplayed();
  context.record.verify(PAL1.blocked, { isMet: !isOpen && isDialogShown, observed: `add dialog opened by Ctrl+N with its links field focused: ${hasField}\n1.5 s after Ctrl+K over it: palette open=${isOpen}, add dialog still shown=${isDialogShown}`, evidence: await context.evidence.step("step5-over-dialog", app) });
}

async function runPal01(context: ScenarioContext): Promise<boolean> {
  const machine = await machineOf(context);
  await waitForMainWindow(machine.app, 30_000);
  await focusWindow(machine, 10_000);
  await opened(context);
  await moved(context);
  await closed(context);
  await blocked(context);
  return true;
}

export const PALETTE_SCENARIOS: Scenario[] = [
  { id: "QA-PAL-01", title: "Open, read, move, and close the palette", checks: Object.values(PAL1), run: runPal01 },
];
