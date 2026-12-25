import type { Guest } from "../guest/ssh.ts";
import { quote } from "../guest/files.ts";
import type { Hypervisor } from "../hypervisor/hypervisor.ts";

const SESSION_BUS = "DBUS_SESSION_BUS_ADDRESS=unix:path=/run/user/1000/bus";

/** Where GNOME's top bar shows the first app indicator, left of the system icons (1440 × 900 framebuffer). */
export const TRAY_ICON = { x: 1318, y: 16 };

/** One labelled menu item; `isChecked` is dbusmenu's `toggle-state` 1 (a check or a chosen radio). */
export type TrayItem = { id: number; label: string; isEnabled: boolean; isChecked: boolean };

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
  if (typeof label === "string") into.push({ id, label, isEnabled: properties.enabled?.data !== false, isChecked: properties["toggle-state"]?.data === 1 });
  for (const child of children) flatten(child.data, into);
  return into;
}

/** The menu's top-level rows in order, a separator as null; hidden rows left out (GNOME does not draw them). */
export async function trayTopRows(guest: Guest): Promise<(string | null)[]> {
  const service = await trayService(guest);
  const call = `${SESSION_BUS} busctl --user --json=short call ${service} /MenuBar com.canonical.dbusmenu GetLayout iias 0 -- 1 0`;
  const reply = JSON.parse(await guest.exec(call)) as { data: [number, LayoutNode] };
  return reply.data[1][2]
    .map((child) => child.data[1])
    .filter((properties) => properties.visible?.data !== false)
    .map((properties) => (properties.type?.data === "separator" ? null : String(properties.label?.data ?? "")));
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
 * The layout is read and the event sent in one guest process: the app rebuilds its menu (new item ids) as jobs change
 * state, so a lookup made in an earlier command can name an id that is gone.
 */
export async function activateTrayItem(guest: Guest, label: string): Promise<void> {
  const service = await trayService(guest);
  const script = `
import json, subprocess, sys
base = ["busctl", "--user"]
def walk(node):
    yield node[0], node[1].get("label", {}).get("data")
    for child in node[2]:
        yield from walk(child["data"])
layout = json.loads(subprocess.check_output(base + ["--json=short", "call", sys.argv[1], "/MenuBar", "com.canonical.dbusmenu", "GetLayout", "iias", "0", "--", "-1", "0"]))
ids = [item for item, text in walk(layout["data"][1]) if text == sys.argv[2]]
if not ids:
    sys.exit("the tray menu has no " + repr(sys.argv[2]))
subprocess.check_call(base + ["call", sys.argv[1], "/MenuBar", "com.canonical.dbusmenu", "Event", "isvu", str(ids[0]), "clicked", "s", "", "0"])
`;
  await guest.exec(`${SESSION_BUS} python3 -c ${quote(script)} ${quote(service)} ${quote(label)}`);
}
