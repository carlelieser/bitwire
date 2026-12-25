// Plugin context actions as the job context menu's fifth group (FEATURES §5
// "Context menu"), and as the palette's Plugin actions group.

import type { MenuItemSpec } from "../components";
import type { ActionCall } from "./perform";
import type { GlobalItem, JobActionItem } from "./surfaces";

export interface PluginMenu {
  group: MenuItemSpec[];
  /** By menu item id. */
  calls: ReadonlyMap<string, ActionCall>;
}

const PREFIX = "plugin:";

/** Menu ids of plugin items start so, and never clash with the app's own. */
export const isPluginItem = (id: string) => id.startsWith(PREFIX);

export function pluginMenu(items: readonly JobActionItem[]): PluginMenu {
  const calls = new Map<string, ActionCall>();
  const group = items.map((item): MenuItemSpec => {
    const id = `${PREFIX}${item.pluginId}/${item.action.id}`;
    calls.set(id, { pluginId: item.pluginId, pluginName: item.pluginName, actionId: item.action.id, label: item.action.label, jobIds: item.jobIds });
    return { id, label: item.action.label, isFromPlugin: true };
  });
  return { group, calls };
}

/** Cancel… and Remove… stay last: the plugin group goes before theirs. */
const LAST_GROUP: ReadonlySet<string> = new Set(["cancel", "remove"]);

export function withPluginGroup(groups: readonly MenuItemSpec[][], group: MenuItemSpec[]): MenuItemSpec[][] {
  if (group.length === 0) {
    return [...groups];
  }
  const last = groups.at(-1);
  const isLastKept = last !== undefined && last.some((item) => LAST_GROUP.has(item.id));
  return isLastKept ? [...groups.slice(0, -1), group, last] : [...groups, group];
}

/** A palette action's call: it is about no job. */
export function globalCall(item: GlobalItem): ActionCall {
  return { pluginId: item.pluginId, pluginName: item.pluginName, actionId: item.action.id, label: item.action.label, jobIds: [] };
}
