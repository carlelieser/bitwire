import type { AppSession } from "../../app/session.ts";
import { waitForLimitText } from "../../app/statusLimit.ts";
import { activateTrayItem, type TrayItem, trayMenuItems } from "../../app/tray.ts";
import { clickRow, openRealSubmenu } from "../../app/trayMenu.ts";
import { press, typeInto } from "../../app/ui.ts";
import type { ScenarioContext } from "../../run/context.ts";
import { waitFor } from "../../run/wait.ts";
import { LIM, PRESETS } from "../limitSpecs.ts";

const SUBMENU = [...PRESETS, "Custom…"];
const WINDOW_AMOUNT = "#limit-window-amount";

/** The Speed limit submenu's items, in the menu's order, as the app publishes them over D-Bus. */
async function speedItems(context: ScenarioContext): Promise<TrayItem[]> {
  return (await trayMenuItems(context.guest)).filter((item) => SUBMENU.includes(item.label));
}

/**
 * P-123 as P-133 amends it: the menu changes within 100 ms. After a change from elsewhere it never shows two checked;
 * after a click in the menu itself, two may show until the redraw, and only the clicked one is checked within 100 ms.
 */
const MENU_DUE_MS = 100;
/** How long the menu is watched after the change, for a second check showing up or the right one coming late. */
const MENU_WATCH_MS = 2_000;

type MenuReading = { afterMs: number; items: TrayItem[] };

/**
 * Reads the submenu from `changedAt` (the status bar showing a change from elsewhere, or the click) for the watch time.
 * From elsewhere: met when the first reading, begun within 100 ms, has only `label` checked and no reading has two.
 * After a click: met when a reading within 100 ms has only `label` checked and none after it has two.
 */
async function watchedMenu(context: ScenarioContext, label: string, changedAt: number, isClick = false) {
  const readings: MenuReading[] = [];
  while (readings.length === 0 || Date.now() - changedAt < MENU_WATCH_MS) {
    const afterMs = Date.now() - changedAt;
    readings.push({ afterMs, items: await speedItems(context) });
  }
  const settled = isClick ? readings.findIndex((reading) => checkedOf(reading.items).join() === label) : 0;
  const first = readings[settled];
  const isFirstRight = first !== undefined && first.afterMs <= MENU_DUE_MS && checkedOf(first.items).join() === label;
  const hasTwo = readings.slice(Math.max(settled, 0)).some((reading) => checkedOf(reading.items).length > 1);
  const since = isClick ? "the click was sent" : "the status bar changed";
  const describe = () => readings.map((reading) => `menu read ${reading.afterMs} ms after ${since}: ${describeItems(reading.items)}`).join("\n");
  // The very first reading already settled but came after 100 ms: a D-Bus read takes about 85 ms, so whether the menu
  // settled inside 100 ms cannot be told from these reads (P-21: UNCLEAR, not FAIL).
  const isUnresolved = settled === 0 && first !== undefined && first.afterMs > MENU_DUE_MS && !hasTwo;
  return { isMet: isFirstRight && !hasTwo, isUnresolved, firstMs: first?.afterMs, describe };
}

const checkedOf = (items: TrayItem[]) => items.filter((item) => item.isChecked).map((item) => item.label);
const describeItems = (items: TrayItem[]) => items.map((item) => `${item.isChecked ? "[x] " : ""}${item.label}${item.isEnabled ? "" : " (off)"}`).join(" | ");

const ROWS = [...PRESETS, null, "Custom…"];

/** Why the real menu could not be used, step by step; empty when every opening worked (check 3.6). */
export const offScreen: string[] = [];

/** Opens the real tray menu and its Speed limit submenu with the pointer; the rows' y, or null (the reason noted). */
async function openSpeedMenu(context: ScenarioContext, step: string): Promise<Map<string, number> | null> {
  const opened = await openRealSubmenu({ guest: context.guest, hypervisor: context.hypervisor }, "Speed limit", ROWS);
  if (typeof opened !== "string") return opened;
  offScreen.push(`${step}: ${opened}`);
  await press(context.hypervisor, ["esc"]);
  return null;
}

/**
 * Chooses a Speed limit row: a real click when the menu is open on screen, else the dbusmenu "clicked" event a click
 * sends (the step is then not verified on screen). When the choice was sent, and how.
 */
async function chooseInTray(context: ScenarioContext, rows: Map<string, number> | null, label: string): Promise<{ sentAt: number; how: string }> {
  const y = rows?.get(label);
  const sentAt = Date.now();
  if (y === undefined) {
    await activateTrayItem(context.guest, label);
    return { sentAt, how: `${label} chosen with the dbusmenu "clicked" event (NOT verified on screen: the real menu did not open)` };
  }
  await clickRow(context.hypervisor, y);
  return { sentAt, how: `${label} clicked in the real menu with the pointer` };
}

/** Closes whatever menu is open, with Escape twice (submenu, then menu). */
async function closeMenu(context: ScenarioContext): Promise<void> {
  await press(context.hypervisor, ["esc"]);
  await press(context.hypervisor, ["esc"]);
}

/** Reopens the real submenu and pictures it: what the screen shows checked after a change. */
async function picturedMenu(context: ScenarioContext, label: string): Promise<string[]> {
  if ((await openSpeedMenu(context, label)) === null) return [];
  const shots = await context.evidence.step(label);
  await closeMenu(context);
  return shots;
}

/** 3.1 and 3.2: the submenu with 1 MB/s in effect, then 10 MB/s chosen in it. */
export async function stepTray(context: ScenarioContext, app: AppSession): Promise<void> {
  offScreen.length = 0;
  const rows = await openSpeedMenu(context, "step3-tray-menu-open");
  const opened = rows === null ? [] : await context.evidence.step("step3-tray-menu-open");
  const before = await speedItems(context);
  const isListed = JSON.stringify(before.map((item) => item.label)) === JSON.stringify(SUBMENU);
  const menuNote = await context.evidence.note("step3-tray-menu.txt", describeItems(before));
  context.record.verify(LIM.trayMenu, { isMet: isListed && checkedOf(before).join() === "1 MB/s", observed: `${describeItems(before)}\n${rows === null ? "(read over D-Bus; the real menu did not open, see 3.6)" : "(the real menu, opened with the pointer: see step3-tray-menu-open)"}`, evidence: [menuNote, ...opened] });
  const { sentAt, how } = await chooseInTray(context, rows, "10 MB/s");
  const [menu, shown] = await Promise.all([watchedMenu(context, "10 MB/s", sentAt, true), waitForLimitText(app, "Speed limit: 10 MB/s", 1_000)]);
  const shots = [...(await context.evidence.step("step3-tray-choice", app)), ...(await picturedMenu(context, "step3-tray-menu-after-click"))];
  const observed = `${how}; the menu reopened after the watch is pictured in step3-tray-menu-after-click when it opened\nstatus bar: "${shown.shown}" ${shown.afterMs} ms after\n${menu.describe()}`;
  const isShown = shown.shown === "Speed limit: 10 MB/s";
  if (isShown && menu.isUnresolved) context.record.unclear(LIM.trayChoice, { observed: `${observed}\nUNCLEAR: no reading showed two checked, but the first reading ended ${menu.firstMs} ms after the click was sent; one D-Bus read takes about 85 ms, so a settle inside 100 ms cannot be told apart`, evidence: shots });
  else context.record.verify(LIM.trayChoice, { isMet: isShown && menu.isMet, observed, evidence: shots });
}

/** 3.4: with the submenu open, the limit set from the CLI (a change from elsewhere, P-133): never two checked. */
export async function stepCli(context: ScenarioContext, app: AppSession): Promise<void> {
  const isOpen = (await openSpeedMenu(context, "step3-cli-menu-open")) !== null;
  const shots = isOpen ? await context.evidence.step("step3-cli-menu-open") : [];
  const said = (await context.guest.exec("~/app/bitwire limit 5M 2>&1; echo exit $?")).trim();
  const returnedAt = Date.now();
  const pictures = isOpen ? (async () => [...(await context.evidence.step("step3-cli-menu-at-once")), ...(await context.evidence.step("step3-cli-menu-later"))])() : Promise.resolve([] as string[]);
  const [menu, shown, open] = await Promise.all([watchedMenu(context, "5 MB/s", returnedAt), waitForLimitText(app, "Speed limit: 5 MB/s", 1_000), pictures]);
  if (isOpen) await closeMenu(context);
  shots.push(...open, ...(await context.evidence.step("step3-cli", app)));
  const where = isOpen ? "the real Speed limit submenu open on screen (step3-cli-menu-open), then pictured while open just after the command and again later (step3-cli-menu-at-once, -later)" : "NOT verified on screen: the real menu did not open (see 3.6); the menu read over D-Bus";
  const observed = `${where}\n\`bitwire limit 5M\` said: ${said}\nstatus bar: "${shown.shown}" ${shown.afterMs} ms after it returned\n${menu.describe().replaceAll("the status bar changed", "the command returned")}`;
  context.record.verify(LIM.trayCli, { isMet: shown.shown === "Speed limit: 5 MB/s" && menu.isMet, observed, evidence: shots });
}

type WindowLook = { inner: string; amount: string; unit: string };

function readLimitWindow(app: AppSession): Promise<WindowLook> {
  return app.browser.execute((amount: string) => ({
    inner: `${window.innerWidth} × ${window.innerHeight}`,
    amount: document.querySelector<HTMLInputElement>(amount)?.value ?? "(no field)",
    unit: document.querySelector<HTMLElement>(".bw-select")?.innerText.trim() ?? "(no unit)",
  }), WINDOW_AMOUNT);
}

/** Opens Custom… from the tray and waits for its window; returns its WebDriver handle. */
async function openCustomWindow(context: ScenarioContext, app: AppSession): Promise<string> {
  const known = await app.browser.getWindowHandles();
  await chooseInTray(context, await openSpeedMenu(context, "step3-custom-open"), "Custom…");
  return waitFor("the Custom… window", 5_000, async () => (await app.browser.getWindowHandles()).find((handle) => !known.includes(handle)));
}

/** 3.3: the Custom… window's size and starting value, then 2.5 MB/s set in it. */
export async function stepWindow(context: ScenarioContext, app: AppSession): Promise<void> {
  const main = await app.browser.getWindowHandle();
  const handle = await openCustomWindow(context, app);
  await app.browser.switchToWindow(handle);
  await app.browser.$(WINDOW_AMOUNT).waitForExist({ timeout: 5_000 });
  const look = await readLimitWindow(app);
  const outer = await app.browser.getWindowRect();
  const shots = await context.evidence.step("step3-custom-window", app);
  await typeInto({ app, hypervisor: context.hypervisor }, WINDOW_AMOUNT, "2.5");
  await press(context.hypervisor, ["ret"]);
  const isClosed = await waitFor("the Custom… window closed", 2_000, async () => ((await app.browser.getWindowHandles()).includes(handle) ? undefined : true)).catch(() => false);
  await app.browser.switchToWindow(main);
  const shown = await waitForLimitText(app, "Speed limit: 2.5 MB/s", 1_000);
  const menu = await watchedMenu(context, "Custom…", Date.now());
  shots.push(...(await context.evidence.step("step3-custom-set", app)), ...(await picturedMenu(context, "step3-custom-menu-after")));
  const isLook = look.inner === "360 × 230" && look.amount === "10" && look.unit === "MB/s";
  const observed = `window: inner ${look.inner}, outer ${outer.width} × ${outer.height}; field "${look.amount}" with "${look.unit}"\nGNOME closes the tray menu at any click or key outside it, so it cannot be open on screen while the window sets the limit; it is pictured reopened after (step3-custom-menu-after)\nafter 2.5 and Enter: closed ${isClosed}; status bar "${shown.shown}" ${shown.afterMs} ms after\n${menu.describe()}`;
  const isMet = isLook && isClosed && shown.shown === "Speed limit: 2.5 MB/s" && menu.isMet;
  context.record.verify(LIM.window, { isMet, observed, evidence: shots });
}

/** The control and the banner read in one go, so the control is read while the banner shows; `undefined` before it shows. */
function readAway(app: AppSession) {
  return app.browser.execute(() => {
    if (!document.body.innerText.includes("Engine stopped")) return undefined;
    const button = [...document.querySelectorAll<HTMLButtonElement>("button.bw-popover-trigger")].find((element) => element.innerText.startsWith("Speed limit:"));
    return { text: button?.innerText.trim() ?? "(no control)", isDisabled: Boolean(button?.disabled || button?.getAttribute("aria-disabled") === "true") };
  });
}

/** 4.1: the engine killed, the control read while the engine-stopped banner shows. */
/** 3.6: whether every step above used the real menu on screen. */
export function recordOnScreen(context: ScenarioContext): void {
  const observed = offScreen.length === 0 ? "the real menu opened with the pointer at every step; the pictures show the checked item" : offScreen.join("\n");
  if (offScreen.length === 0) context.record.verify(LIM.onScreen, { isMet: true, observed, evidence: [] });
  else context.record.blockRemaining([LIM.onScreen], observed);
}

export async function stepAway(context: ScenarioContext, app: AppSession): Promise<void> {
  const pid = (await context.guest.exec("pgrep -x bitwired")).trim();
  await context.guest.exec(`kill -KILL ${pid}`);
  const seen = await waitFor("the engine-stopped banner", 2_000, () => readAway(app)).catch(() => undefined);
  const shots = await context.evidence.step("step4-away", app);
  const observed = seen ? `with the banner shown: ${JSON.stringify(seen)}` : "no engine-stopped banner within 2 s";
  context.record.verify(LIM.away, { isMet: seen?.isDisabled === true, observed, evidence: shots });
}
