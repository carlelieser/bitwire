// GNOME's drawing of the tray menu (the Ubuntu AppIndicators extension), opened with the real pointer: where its rows
// are, so a step can click them as a person does. Measured on the 1440 × 900 guest (run 2026-12-25T0904): the first
// row's middle at y 62, 36 px a row, 19 px more for a separator; a submenu opens inline under its row.

import type { Guest } from "../guest/ssh.ts";
import type { Hypervisor } from "../hypervisor/hypervisor.ts";
import { TRAY_ICON, trayTopRows } from "./tray.ts";

const SESSION_BUS = "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus";
const FIRST_ROW_Y = 62;
const ROW_PX = 36;
const SEPARATOR_PX = 19;
const ROW_X = 1281;
/** The menu draws from the app's layout; the first opening of a run can take more than a second. */
const MENU_SETTLE_MS = 2_000;

const pause = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

/** The y of each row from the top, by the order of the rows; a separator only adds its gap. */
export function rowYs(rows: readonly (string | null)[], firstY = FIRST_ROW_Y): Map<string, number> {
  const ys = new Map<string, number>();
  let y = firstY;
  for (const row of rows) {
    if (row === null) {
      y += SEPARATOR_PX;
      continue;
    }
    ys.set(row, y);
    y += ROW_PX;
  }
  return ys;
}

/**
 * Opens the tray menu with one right click on the icon (on GNOME a left click toggles the window: the Architect on #552), then the named submenu inline. Returns the submenu's rows' y,
 * or the reason the menu did not open: GNOME sends the app AboutToShow or an "opened" event when it draws the menu.
 */
export async function openRealSubmenu(machine: { guest: Guest; hypervisor: Hypervisor }, submenu: string, items: readonly (string | null)[]): Promise<Map<string, number> | string> {
  const top = rowYs(await trayTopRows(machine.guest));
  const parentY = top.get(submenu);
  if (parentY === undefined) throw new Error(`the tray menu has no row ${submenu}`);
  await machine.guest.exec(`sh -c '${SESSION_BUS} nohup dbus-monitor --session "type=method_call,interface=com.canonical.dbusmenu" > /tmp/qa-menu-calls.txt 2>&1 & echo $! > /tmp/qa-menu-mon.pid'`);
  await pause(300);
  await machine.hypervisor.click(TRAY_ICON, "right");
  await pause(MENU_SETTLE_MS);
  const calls = await machine.guest.exec("kill $(cat /tmp/qa-menu-mon.pid) 2>/dev/null; grep -c -E 'member=AboutToShow|string \"opened\"' /tmp/qa-menu-calls.txt || true");
  if (Number(calls.trim()) === 0) return "one right click on the tray icon highlighted it, but GNOME drew no menu and sent the app no AboutToShow or opened event within 2 s";
  await machine.hypervisor.click({ x: ROW_X, y: parentY });
  await pause(1_000);
  return rowYs(items, parentY + ROW_PX + 1);
}

/** Clicks a row of an open menu with the real pointer. */
export async function clickRow(hypervisor: Hypervisor, y: number): Promise<void> {
  await hypervisor.click({ x: ROW_X, y });
}
