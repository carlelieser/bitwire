import type { MenuItemSpec } from "../components";
import { message } from "../i18n";
import { type ColumnKey, type ColumnLayout, columnKeys, columnLabel, isHideable, isShown } from "./columns";

const RESET = "reset";

export function columnMenuGroups(layout: ColumnLayout): MenuItemSpec[][] {
  const columns = columnKeys().map((key) => ({ id: key, label: columnLabel(key), isChecked: isShown(layout, key), isDisabled: !isHideable(key) }));
  return [columns, [{ id: RESET, label: message("jobs-reset-columns") }]];
}

export type ColumnChoice = { type: "reset" } | { type: "toggle"; key: ColumnKey };

export function columnChoice(id: string): ColumnChoice {
  return id === RESET ? { type: "reset" } : { type: "toggle", key: id as ColumnKey };
}
