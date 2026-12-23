// The actions plugins place in the tray (PLUGINS §7.1, FEATURES §5 "Tray and
// menu bar"): the **Plugins** submenu the shell draws from what the window
// sends, and what choosing an item does. The shell checks and cleans the list
// again; the window keeps the actions the tokens stand for.

import type { Contributor } from "./surfaces";
import type { ActionCall } from "./perform";
import { shownText } from "./text";

/** Actions in the submenu in all. */
export const TRAY_ITEMS = 32;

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

/** An action to list, before it has a token. */
export interface Listing {
  label: string;
  call: ActionCall;
}

/** A plugin's actions to list under its name. */
export interface ListedPlugin {
  name: string;
  items: Listing[];
}

/** Each running plugin's global actions with placement `tray`, in plugin order, up to `TRAY_ITEMS`; a global action has no `when` (PLUGINS §7.1), so every one is listed. */
export function trayMenu(plugins: readonly Contributor[]): ListedPlugin[] {
  let count = 0;
  const listed: ListedPlugin[] = [];
  for (const plugin of plugins) {
    const name = shownText(plugin.name, "label");
    const items: Listing[] = [];
    for (const action of plugin.description.globalActions.filter((each) => each.placement === "tray")) {
      const label = shownText(action.label, "label");
      if (label !== "" && count < TRAY_ITEMS) {
        count += 1;
        items.push({ label, call: { pluginId: plugin.id, pluginName: plugin.name, actionId: action.id, label: action.label, jobIds: [] } });
      }
    }
    if (name !== "" && items.length > 0) {
      listed.push({ name, items });
    }
  }
  return listed;
}

/** The menu as the shell is sent it: each action's token is `<generation>.<index>`, and `calls` says what each stands for. */
function numbered(menu: readonly ListedPlugin[], generation: number): { groups: TrayGroup[]; calls: Map<string, ActionCall> } {
  const calls = new Map<string, ActionCall>();
  const groups = menu.map((plugin) => ({
    name: plugin.name,
    items: plugin.items.map((item) => {
      const token = `${generation}.${calls.size}`;
      calls.set(token, item.call);
      return { token, label: item.label };
    }),
  }));
  return { groups, calls };
}

export interface TrayPorts {
  /** Gives the shell the list the submenu is drawn from; it answers with the tokens it kept, and refuses a list it cannot take. */
  publish: (groups: TrayGroup[]) => Promise<string[]>;
  /** Runs an action as the palette's are run. */
  run: (call: ActionCall) => void;
  toast: (message: string) => void;
}

/**
 * Tokens are opaque and last as long as the list they were sent in: each list
 * sent is a generation, and only the tokens the shell kept of the latest one
 * stand for an action.
 */
export class TrayPlugins {
  private generation = 0;
  private current: ReadonlyMap<string, ActionCall> = new Map();
  private sent: string | undefined;

  constructor(private readonly ports: TrayPorts) {}

  /** Tells the shell of the menu when it is not the one it has; settles once the shell has answered. */
  async update(menu: readonly ListedPlugin[]): Promise<void> {
    const key = JSON.stringify(menu);
    if (key === this.sent) {
      return;
    }
    this.sent = key;
    this.generation += 1;
    const generation = this.generation;
    const { groups, calls } = numbered(menu, generation);
    this.current = new Map();
    try {
      const kept = await this.ports.publish(groups);
      if (generation === this.generation) {
        this.current = new Map(kept.flatMap((token) => [...calls].filter(([listed]) => listed === token)));
      }
    } catch {
      if (generation === this.generation) {
        this.sent = undefined;
        this.ports.toast("The tray's Plugins menu couldn't be updated.");
      }
    }
  }

  /**
   * The shell says an item was chosen. A plugin turned off since is asked all
   * the same, and the engine's refusal is the runner's toast; a token of an
   * older list, or one the shell did not keep, is none of ours.
   */
  choose(token: string): void {
    const call = this.current.get(token);
    if (call === undefined) {
      this.ports.toast("That Plugins menu item is no longer available.");
      return;
    }
    this.ports.run(call);
  }
}
