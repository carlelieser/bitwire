// The header's context menu: which columns show, and the way back to the
// defaults (FEATURES §5 "Job list").

import type { MenuItemSpec } from "../components";
import { type ColumnKey, type ColumnLayout, columnKeys, columnLabel, isHideable, isShown } from "./columns";

const RESET = "reset";

/** The columns as switches, then Reset columns. Name is on and cannot be turned off. */
export function columnMenuGroups(layout: ColumnLayout): MenuItemSpec[][] {
  const columns = columnKeys().map((key) => ({ id: key, label: columnLabel(key), isChecked: isShown(layout, key), isDisabled: !isHideable(key) }));
  return [columns, [{ id: RESET, label: "Reset columns" }]];
}

export type ColumnChoice = { type: "reset" } | { type: "toggle"; key: ColumnKey };

export function columnChoice(id: string): ColumnChoice {
  return id === RESET ? { type: "reset" } : { type: "toggle", key: id as ColumnKey };
}
