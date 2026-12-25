// The multi-selection pane's buttons, made from the context menu's groups
// (FEATURES §5 "Detail pane"): which fit its width, and what goes under More.

import type { MenuItemSpec } from "../components";

export interface PaneAction {
  item: MenuItemSpec;
  group: number;
}

export interface PaneParts {
  actions: PaneAction[];
  note: MenuItemSpec | undefined;
}

export function paneParts(groups: readonly (readonly MenuItemSpec[])[]): PaneParts {
  const items = groups.flatMap((group, index) => group.map((item) => ({ item, group: index })));
  return { actions: items.filter((entry) => entry.item.isNote !== true), note: items.find((entry) => entry.item.isNote === true)?.item };
}

/** A More button of `moreWidth` follows the buttons unless all fit. */
export function fitCount(widths: readonly number[], available: number, moreWidth: number, gap: number): number {
  const widthOf = (count: number) => widths.slice(0, count).reduce((sum, width) => sum + width, 0) + gap * Math.max(0, count - 1);
  if (widthOf(widths.length) <= available) {
    return widths.length;
  }
  let count = widths.length - 1;
  while (count > 0 && widthOf(count) + gap + moreWidth > available) {
    count -= 1;
  }
  return count;
}

/** When any action is unavailable, the menu ends with `note`, which describes them. */
export function overflowGroups(actions: readonly PaneAction[], count: number, note?: MenuItemSpec): MenuItemSpec[][] {
  const groups: MenuItemSpec[][] = [];
  let last: number | undefined;
  for (const entry of actions.slice(count)) {
    if (entry.group !== last) {
      groups.push([]);
      last = entry.group;
    }
    groups.at(-1)?.push(entry.item);
  }
  if (note !== undefined && groups.some((group) => group.some((item) => item.isUnavailable === true))) {
    groups.push([note]);
  }
  return groups;
}
