// The job context menu as the Menu component takes it: item specs, and what
// choosing each one does.

import type { MenuItemSpec } from "../components";
import { OVER_CAP_NOTE, OVER_CAP_TEXT } from "./byId";
import { ACTION_LABELS, type JobAction, type MenuEntry } from "./actions";

/** What choosing an item does. */
export interface Choice {
  action: JobAction;
  ids: string[];
  /** The queue for Move to queue. */
  queue?: string;
}

export interface MenuModel {
  groups: MenuItemSpec[][];
  /** By item id. */
  choices: ReadonlyMap<string, Choice>;
}

function queueItems(entry: MenuEntry, choices: Map<string, Choice>): MenuItemSpec[] {
  return (entry.targets ?? []).map((target) => {
    const id = `${entry.action}:${target.id}`;
    choices.set(id, { action: entry.action, ids: target.ids, queue: target.id });
    return { id, label: target.name };
  });
}

/** The items that a selection too large leaves unavailable, together, then the one line that says why. */
function unavailableGroup(entries: readonly MenuEntry[]): MenuItemSpec[] {
  const items = entries.map((entry): MenuItemSpec => ({ id: entry.action, label: ACTION_LABELS[entry.action], isUnavailable: true, describedBy: "bw-menu-cap-note", hint: entry.hint ?? OVER_CAP_TEXT }));
  return [...items, { id: "cap-note", label: OVER_CAP_NOTE, isNote: true }];
}

const isRemoval = (entry: MenuEntry) => entry.action === "cancel" || entry.action === "remove";

/** One item per entry; Move to queue holds a submenu of the queues. The unavailable items go before Cancel and Remove. */
export function menuModel(entries: readonly (readonly MenuEntry[])[]): MenuModel {
  const choices = new Map<string, Choice>();
  const unavailable = entries.flat().filter((entry) => entry.isDisabled === true);
  const available = entries.map((group) => group.filter((entry) => entry.isDisabled !== true)).filter((group) => group.length > 0);
  const groups = available.map((group) =>
    group.map((entry): MenuItemSpec => {
      const label = ACTION_LABELS[entry.action];
      if (entry.targets === undefined) {
        choices.set(entry.action, { action: entry.action, ids: entry.ids });
        return { id: entry.action, label };
      }
      return { id: entry.action, label, items: queueItems(entry, choices) };
    }),
  );
  if (unavailable.length > 0) {
    const last = available.at(-1);
    groups.splice(last?.some(isRemoval) === true ? groups.length - 1 : groups.length, 0, unavailableGroup(unavailable));
  }
  return { groups, choices };
}
