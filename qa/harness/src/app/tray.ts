import type { Guest } from "../guest/ssh.ts";
import type { Hypervisor } from "../hypervisor/hypervisor.ts";

const SESSION_BUS = "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus";

/** Where GNOME's top bar shows the first app indicator, left of the system icons (1440 × 900 framebuffer). */
export const TRAY_ICON = { x: 1318, y: 16 };

export type TrayItem = { id: number; label: string; isEnabled: boolean };

/** Right-clicks Bitwire's tray icon with the real pointer, as a person opens its menu (FEATURES §F-5.1 Tray). */
export async function rightClickTrayIcon(hypervisor: Hypervisor): Promise<void> {
  await hypervisor.click(TRAY_ICON, "right");
}

/** The D-Bus name of the app's StatusNotifierItem, found by the desktop process's pid. */
async function trayService(guest: Guest): Promise<string> {
  const pid = (await guest.exec("pgrep -x bitwire-desktop | head -1")).trim();
  const names = await guest.exec(`${SESSION_BUS} busctl --user list --no-legend | awk '{print $1}'`);
  const name = names.split("\n").find((line) => line.startsWith(`org.kde.StatusNotifierItem-${pid}-`));
  if (!name) throw new Error(`no tray item for bitwire-desktop pid ${pid}`);
  return name;
}

type LayoutNode = [number, Record<string, { type: string; data: unknown }>, { type: string; data: LayoutNode }[]];

function flatten(node: LayoutNode, into: TrayItem[]): TrayItem[] {
  const [id, properties, children] = node;
  const label = properties.label?.data;
  if (typeof label === "string") into.push({ id, label, isEnabled: properties.enabled?.data !== false });
  for (const child of children) flatten(child.data, into);
  return into;
}

/** Every labelled item of the tray menu as the app publishes it (com.canonical.dbusmenu), submenus included. */
export async function trayMenuItems(guest: Guest): Promise<TrayItem[]> {
  const service = await trayService(guest);
  const call = `${SESSION_BUS} busctl --user --json=short call ${service} /MenuBar com.canonical.dbusmenu GetLayout iias 0 -- -1 0`;
  const reply = JSON.parse(await guest.exec(call)) as { data: [number, LayoutNode] };
  return flatten(reply.data[1], []);
}

/**
 * Activates a tray menu item with the message the desktop sends when a person clicks it (dbusmenu `Event`
 * "clicked"). Used where the guest's shell does not open the menu for the harness's pointer; the report says so.
 */
export async function activateTrayItem(guest: Guest, label: string): Promise<void> {
  const item = (await trayMenuItems(guest)).find((candidate) => candidate.label === label);
  if (!item) throw new Error(`the tray menu has no "${label}"`);
  const service = await trayService(guest);
  await guest.exec(`${SESSION_BUS} busctl --user call ${service} /MenuBar com.canonical.dbusmenu Event isvu ${item.id} clicked s "" 0`);
}
