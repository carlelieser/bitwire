// The actions plugins place in the tray (PLUGINS §7.1, FEATURES §5 "Tray and
// menu bar"): the **Plugins** submenu the shell draws from what the window
// sends, and what choosing an item does. The shell checks and cleans the list
// again; the window keeps the actions the tokens stand for.

import type { Contributor } from "./surfaces";
import type { ActionCall } from "./perform";
import { shownText } from "./text";

/** Actions in the submenu in all. */
export const TRAY_ITEMS = 32;
/** Calls kept for tokens no longer listed, so a late choice says what plugin it was. */
const REMEMBERED = 256;

/** An action as the shell lists it; `token` is what comes back when it is chosen. */
export interface TrayItem {
  token: string;
  label: string;
}

/** One plugin's actions under its name. */
export interface TrayGroup {
  name: string;
  items: TrayItem[];
}

export interface TrayMenu {
  groups: TrayGroup[];
  /** By token. */
  calls: ReadonlyMap<string, ActionCall>;
}

/** Each running plugin's global actions with placement `tray`, in plugin order, up to `TRAY_ITEMS`; a global action has no `when` (PLUGINS §7.1), so every one is listed. */
export function trayMenu(plugins: readonly Contributor[]): TrayMenu {
  const calls = new Map<string, ActionCall>();
  const groups: TrayGroup[] = [];
  for (const plugin of plugins) {
    const name = shownText(plugin.name, "label");
    const items: TrayItem[] = [];
    for (const action of plugin.description.globalActions.filter((each) => each.placement === "tray")) {
      const label = shownText(action.label, "label");
      if (label === "" || calls.size >= TRAY_ITEMS) {
        continue;
      }
      const token = `${plugin.id}/${action.id}`;
      calls.set(token, { pluginId: plugin.id, pluginName: plugin.name, actionId: action.id, label: action.label, jobIds: [] });
      items.push({ token, label });
    }
    if (name !== "" && items.length > 0) {
      groups.push({ name, items });
    }
  }
  return { groups, calls };
}

export interface TrayPorts {
  /** Gives the shell the list the submenu is drawn from; refused when the shell cannot take it. */
  publish: (groups: TrayGroup[]) => Promise<void>;
  /** Runs an action as the palette's are run. */
  run: (call: ActionCall) => void;
  toast: (message: string) => void;
}

export class TrayPlugins {
  private readonly known = new Map<string, ActionCall>();
  private sent: string | undefined;

  constructor(private readonly ports: TrayPorts) {}

  /** Tells the shell of the menu when it is not the one it has; settles once the shell has answered. */
  async update(menu: TrayMenu): Promise<void> {
    menu.calls.forEach((call, token) => {
      this.known.delete(token);
      this.known.set(token, call);
    });
    [...this.known.keys()].slice(0, Math.max(0, this.known.size - REMEMBERED)).forEach((token) => this.known.delete(token));
    const text = JSON.stringify(menu.groups);
    if (text === this.sent) {
      return;
    }
    this.sent = text;
    try {
      await this.ports.publish(menu.groups);
    } catch {
      this.sent = undefined;
      this.ports.toast("The tray's Plugins menu couldn't be updated.");
    }
  }

  /**
   * The shell says an item was chosen. A plugin turned off since is asked all
   * the same, and the engine's refusal is the runner's toast; a token never
   * listed is none of ours.
   */
  choose(token: string): void {
    const call = this.known.get(token);
    if (call === undefined) {
      this.ports.toast("That Plugins menu item is no longer available.");
      return;
    }
    this.ports.run(call);
  }
}
