import type { SortKey } from "./table";
import { message } from "../i18n";

export type ColumnKey = SortKey;

export interface ColumnWidth {
  key: ColumnKey;
  /** Pixels. */
  width: number;
  /** Kept in the layout but not drawn; a column absent here is shown. */
  isHidden?: boolean;
}

export type ColumnLayout = readonly ColumnWidth[];

interface ColumnSpec {
  labelId: string;
  width: number;
  min: number;
  isEnd: boolean;
  /** Not drawn until the person turns it on. */
  isHiddenByDefault?: boolean;
}

/** In default order. */
const SPECS: Record<ColumnKey, ColumnSpec> = {
  name: { labelId: "jobs-column-name", width: 200, min: 112, isEnd: false },
  size: { labelId: "jobs-column-size", width: 76, min: 72, isEnd: true },
  progress: { labelId: "jobs-column-progress", width: 120, min: 48, isEnd: false },
  speed: { labelId: "jobs-column-speed", width: 84, min: 80, isEnd: true },
  eta: { labelId: "jobs-column-eta", width: 64, min: 56, isEnd: true },
  state: { labelId: "jobs-column-state", width: 216, min: 140, isEnd: false },
  added: { labelId: "jobs-column-added", width: 88, min: 80, isEnd: false },
  connections: { labelId: "jobs-column-connections", width: 104, min: 96, isEnd: true, isHiddenByDefault: true },
  checksum: { labelId: "jobs-column-checksum", width: 112, min: 104, isEnd: false, isHiddenByDefault: true },
};

export const MAX_WIDTH = 640;

/** Shown only while the list is wide enough; the first goes first. Checksum and Connections are last: they are shown only because the person asked for them. */
const DROP_ORDER: readonly ColumnKey[] = ["added", "eta", "size", "speed", "checksum", "connections"];

/** State narrows last, so its icon and label are never cut. */
const NARROW_ORDER: readonly ColumnKey[] = ["name", "progress", "state"];

export const PROGRESS_ROOM_FOR_PERCENT = 104;

export const STATE_ROOM_FOR_ACTION = 168;

const KEYS = Object.keys(SPECS) as ColumnKey[];

export function columnLabel(key: ColumnKey): string {
  return message(SPECS[key].labelId);
}

export function isEndColumn(key: ColumnKey): boolean {
  return SPECS[key].isEnd;
}

export function minWidth(key: ColumnKey): number {
  return SPECS[key].min;
}

export function defaultLayout(): ColumnLayout {
  return KEYS.map((key) => ({ key, width: SPECS[key].width, ...(SPECS[key].isHiddenByDefault ? { isHidden: true } : {}) }));
}

/** Every column but Name can be hidden (FEATURES §5 "Job list"). */
export function isHideable(key: ColumnKey): boolean {
  return key !== "name";
}

export function columnKeys(): readonly ColumnKey[] {
  return KEYS;
}

export function isShown(layout: ColumnLayout, key: ColumnKey): boolean {
  return layout.find((column) => column.key === key)?.isHidden !== true;
}

export function shownColumns(layout: ColumnLayout): ColumnLayout {
  return layout.filter((column) => column.isHidden !== true);
}

export function toggleColumn(layout: ColumnLayout, key: ColumnKey): ColumnLayout {
  if (!isHideable(key)) {
    return layout;
  }
  return layout.map((column) => (column.key === key ? { key, width: column.width, ...(column.isHidden === true ? {} : { isHidden: true }) } : column));
}

export function clampWidth(key: ColumnKey, wanted: number): number {
  if (!Number.isFinite(wanted)) {
    return SPECS[key].width;
  }
  return Math.round(Math.min(MAX_WIDTH, Math.max(SPECS[key].min, wanted)));
}

export function resizeColumn(layout: ColumnLayout, key: ColumnKey, wanted: number): ColumnLayout {
  return layout.map((column) => (column.key === key ? { ...column, width: clampWidth(key, wanted) } : column));
}

export function moveColumn(layout: ColumnLayout, key: ColumnKey, target: ColumnKey): ColumnLayout {
  const moving = layout.find((column) => column.key === key);
  const to = layout.findIndex((column) => column.key === target);
  if (moving === undefined || to < 0 || key === target) {
    return layout;
  }
  const rest = layout.filter((column) => column.key !== key);
  return [...rest.slice(0, to), moving, ...rest.slice(to)];
}

export function neighbour(keys: readonly ColumnKey[], key: ColumnKey, step: -1 | 1): ColumnKey | undefined {
  return keys[keys.indexOf(key) + step];
}

export function fitColumns(layout: ColumnLayout, available: number): ColumnLayout {
  let shown = shownColumns(layout);
  for (const dropped of DROP_ORDER) {
    if (totalWidth(shown) <= available) {
      break;
    }
    shown = shown.filter((column) => column.key !== dropped);
  }
  return narrow(shown, available);
}

function totalWidth(layout: ColumnLayout): number {
  return layout.reduce((sum, column) => sum + column.width, 0);
}

function narrow(layout: ColumnLayout, available: number): ColumnLayout {
  let deficit = totalWidth(layout) - available;
  if (deficit <= 0) {
    return layout;
  }
  const widths = new Map(layout.map((column) => [column.key, column.width]));
  for (const key of NARROW_ORDER) {
    const width = widths.get(key);
    if (width !== undefined && deficit > 0) {
      const given = Math.min(deficit, Math.max(0, width - SPECS[key].min));
      widths.set(key, width - given);
      deficit -= given;
    }
  }
  return layout.map((column) => ({ key: column.key, width: widths.get(column.key) ?? column.width }));
}

export function trackTemplate(shown: ColumnLayout): string {
  return `${shown.map((column) => `${column.width}px`).join(" ")} minmax(0, 1fr)`;
}

export function serializeLayout(layout: ColumnLayout): string {
  return JSON.stringify({ version: 1, columns: layout });
}

/** `null` for stored text this version did not write; a column added since takes its default place at the end. */
export function parseLayout(text: string | null): ColumnLayout | null {
  if (text === null) {
    return null;
  }
  let stored: unknown;
  try {
    stored = JSON.parse(text);
  } catch (error) {
    if (error instanceof SyntaxError) {
      return null;
    }
    throw error;
  }
  return validLayout(stored);
}

function validLayout(stored: unknown): ColumnLayout | null {
  const { version, columns } = (stored ?? {}) as { version?: unknown; columns?: unknown };
  if (version !== 1 || !Array.isArray(columns)) {
    return null;
  }
  const layout = columns.map((column: ColumnWidth) => ({ key: column?.key, width: Number(column?.width), isHidden: column?.isHidden === true }));
  const isEachKnownOnce = layout.every((column) => KEYS.includes(column.key) && layout.filter((other) => other.key === column.key).length === 1);
  if (!isEachKnownOnce) {
    return null;
  }
  const added = defaultLayout().filter((column) => !layout.some((other) => other.key === column.key));
  return normalize([...(layout as ColumnWidth[]), ...added]);
}

function normalize(layout: ColumnLayout): ColumnLayout {
  return layout.map((column) => ({ key: column.key, width: clampWidth(column.key, column.width), ...(column.isHidden === true && isHideable(column.key) ? { isHidden: true } : {}) }));
}
