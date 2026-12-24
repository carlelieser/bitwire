// The job context menu as the Menu component takes it: item specs, and what
// choosing each one does.

import type { MenuItemSpec } from "../components";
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

/** One item per entry; Move to queue holds a submenu of the queues. */
export function menuModel(entries: readonly (readonly MenuEntry[])[]): MenuModel {
  const choices = new Map<string, Choice>();
  const groups = entries.map((group) =>
    group.map((entry): MenuItemSpec => {
      const label = ACTION_LABELS[entry.action];
      if (entry.targets === undefined) {
        choices.set(entry.action, { action: entry.action, ids: entry.ids });
        return entry.isDisabled === true ? { id: entry.action, label, isDisabled: true, hint: entry.hint ?? "" } : { id: entry.action, label };
      }
      return { id: entry.action, label, items: queueItems(entry, choices) };
    }),
  );
  return { groups, choices };
}
