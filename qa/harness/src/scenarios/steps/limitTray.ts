import type { AppSession } from "../../app/session.ts";
import { waitForLimitText } from "../../app/statusLimit.ts";
import { activateTrayItem, type TrayItem, trayMenuItems } from "../../app/tray.ts";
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

/** How long the menu gets to show the limit in effect before its checks are scored; how long it took is reported. */
const MENU_BOUND_MS = 5_000;

/** Reads the submenu until only `label` is checked, up to the bound; returns the first reading, the last, and when. */
async function settledMenu(context: ScenarioContext, label: string) {
  const started = Date.now();
  const first = await speedItems(context);
  let last = first;
  const isSettled = await waitFor(`only ${label} checked in the tray`, MENU_BOUND_MS, async () => {
    last = await speedItems(context);
    return checkedOf(last).join() === label ? true : undefined;
  }).then(() => true, () => false);
  const describe = () => `menu at once: ${describeItems(first)}\nmenu ${isSettled ? `with only ${label} checked after ${Date.now() - started} ms` : `still, after ${MENU_BOUND_MS} ms`}: ${describeItems(last)}`;
  return { isSettled, describe };
}

const checkedOf = (items: TrayItem[]) => items.filter((item) => item.isChecked).map((item) => item.label);
const describeItems = (items: TrayItem[]) => items.map((item) => `${item.isChecked ? "[x] " : ""}${item.label}${item.isEnabled ? "" : " (off)"}`).join(" | ");

/** Sends the tray's "clicked" event for the item and times it; the status bar's 1 s bound starts when it returns. */
async function chooseInTray(context: ScenarioContext, label: string): Promise<number> {
  const started = Date.now();
  await activateTrayItem(context.guest, label);
  return Date.now() - started;
}

/** 3.1 and 3.2: the submenu with 1 MB/s in effect, then 10 MB/s chosen in it. */
export async function stepTray(context: ScenarioContext, app: AppSession): Promise<void> {
  const before = await speedItems(context);
  const isListed = JSON.stringify(before.map((item) => item.label)) === JSON.stringify(SUBMENU);
  const menuNote = await context.evidence.note("step3-tray-menu.txt", describeItems(before));
  context.record.verify(LIM.trayMenu, { isMet: isListed && checkedOf(before).join() === "1 MB/s", observed: describeItems(before), evidence: [menuNote] });
  const callMs = await chooseInTray(context, "10 MB/s");
  const shown = await waitForLimitText(app, "Speed limit: 10 MB/s", 1_000);
  const menu = await settledMenu(context, "10 MB/s");
  const shots = await context.evidence.step("step3-tray-choice", app);
  const observed = `the tray's clicked event for 10 MB/s took ${callMs} ms to send\nstatus bar: "${shown.shown}" ${shown.afterMs} ms after\n${menu.describe()}`;
  context.record.verify(LIM.trayChoice, { isMet: shown.shown === "Speed limit: 10 MB/s" && menu.isSettled, observed, evidence: shots });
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
  await chooseInTray(context, "Custom…");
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
  const menu = await settledMenu(context, "Custom…");
  shots.push(...(await context.evidence.step("step3-custom-set", app)));
  const isLook = look.inner === "360 × 230" && look.amount === "10" && look.unit === "MB/s";
  const observed = `window: inner ${look.inner}, outer ${outer.width} × ${outer.height}; field "${look.amount}" with "${look.unit}"\nafter 2.5 and Enter: closed ${isClosed}; status bar "${shown.shown}" ${shown.afterMs} ms after\n${menu.describe()}`;
  const isMet = isLook && isClosed && shown.shown === "Speed limit: 2.5 MB/s" && menu.isSettled;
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
export async function stepAway(context: ScenarioContext, app: AppSession): Promise<void> {
  const pid = (await context.guest.exec("pgrep -x bitwired")).trim();
  await context.guest.exec(`kill -KILL ${pid}`);
  const seen = await waitFor("the engine-stopped banner", 2_000, () => readAway(app)).catch(() => undefined);
  const shots = await context.evidence.step("step4-away", app);
  const observed = seen ? `with the banner shown: ${JSON.stringify(seen)}` : "no engine-stopped banner within 2 s";
  context.record.verify(LIM.away, { isMet: seen?.isDisabled === true, observed, evidence: shots });
}
