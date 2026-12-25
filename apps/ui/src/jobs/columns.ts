// The job list's columns: their order and widths, kept per view
// (FEATURES §5 "Job list": headers drag to reorder and resize; the layout persists).

import type { SortKey } from "./table";

export type ColumnKey = SortKey;

export interface ColumnWidth {
  key: ColumnKey;
  /** Pixels. */
  width: number;
  /** Kept in the layout but not drawn; a column absent here is shown. */
  isHidden?: boolean;
}

/** Every column, once, in display order. */
export type ColumnLayout = readonly ColumnWidth[];

interface ColumnSpec {
  label: string;
  width: number;
  min: number;
  isEnd: boolean;
  /** Not drawn until the person turns it on. */
  isHiddenByDefault?: boolean;
}

/** In default order. */
const SPECS: Record<ColumnKey, ColumnSpec> = {
  name: { label: "Name", width: 200, min: 112, isEnd: false },
  size: { label: "Size", width: 76, min: 72, isEnd: true },
  progress: { label: "Progress", width: 120, min: 48, isEnd: false },
  speed: { label: "Speed", width: 84, min: 80, isEnd: true },
  eta: { label: "ETA", width: 64, min: 56, isEnd: true },
  state: { label: "State", width: 216, min: 140, isEnd: false },
  added: { label: "Added", width: 88, min: 80, isEnd: false },
  connections: { label: "Connections", width: 104, min: 96, isEnd: true, isHiddenByDefault: true },
  checksum: { label: "Checksum", width: 112, min: 104, isEnd: false, isHiddenByDefault: true },
};

export const MAX_WIDTH = 640;

/** Shown only while the list is wide enough; the first goes first. Checksum and Connections are last: they are shown only because the person asked for them. */
const DROP_ORDER: readonly ColumnKey[] = ["added", "eta", "size", "speed", "checksum", "connections"];

/** Once the others have gone, the columns that stay narrow in this order (P-167): Name is cut first, then Progress keeps its bar alone, then State's detail is cut. Each stops at its minimum: Name about 12 characters, Progress its bar, State its icon and longest label. */
const NARROW_ORDER: readonly ColumnKey[] = ["name", "progress", "state"];

/** Pixels of Progress that hold its bar and its percentage; narrower, the bar is shown alone (P-167). */
export const PROGRESS_ROOM_FOR_PERCENT = 104;

/** Pixels of State that hold its icon, its longest label, and the row's action button; narrower, the button is not shown (P-173). */
export const STATE_ROOM_FOR_ACTION = 168;

const KEYS = Object.keys(SPECS) as ColumnKey[];

export function columnLabel(key: ColumnKey): string {
  return SPECS[key].label;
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

/** In every column's default order, which the header menu lists. */
export function columnKeys(): readonly ColumnKey[] {
  return KEYS;
}

export function isShown(layout: ColumnLayout, key: ColumnKey): boolean {
  return layout.find((column) => column.key === key)?.isHidden !== true;
}

/** The columns drawn, in layout order. */
export function shownColumns(layout: ColumnLayout): ColumnLayout {
  return layout.filter((column) => column.isHidden !== true);
}

/** Shows a hidden column where it was, or hides a shown one; Name stays. */
export function toggleColumn(layout: ColumnLayout, key: ColumnKey): ColumnLayout {
  if (!isHideable(key)) {
    return layout;
  }
  return layout.map((column) => (column.key === key ? { key, width: column.width, ...(column.isHidden === true ? {} : { isHidden: true }) } : column));
}

/** Within the column's limits; the default when `wanted` is not a number. */
export function clampWidth(key: ColumnKey, wanted: number): number {
  if (!Number.isFinite(wanted)) {
    return SPECS[key].width;
  }
  return Math.round(Math.min(MAX_WIDTH, Math.max(SPECS[key].min, wanted)));
}

export function resizeColumn(layout: ColumnLayout, key: ColumnKey, wanted: number): ColumnLayout {
  return layout.map((column) => (column.key === key ? { ...column, width: clampWidth(key, wanted) } : column));
}

/** `key` takes the place of `target`; the columns between shift over. */
export function moveColumn(layout: ColumnLayout, key: ColumnKey, target: ColumnKey): ColumnLayout {
  const moving = layout.find((column) => column.key === key);
  const to = layout.findIndex((column) => column.key === target);
  if (moving === undefined || to < 0 || key === target) {
    return layout;
  }
  const rest = layout.filter((column) => column.key !== key);
  return [...rest.slice(0, to), moving, ...rest.slice(to)];
}

/** The key `step` places from `key` among `keys`; `undefined` past either end. */
export function neighbour(keys: readonly ColumnKey[], key: ColumnKey, step: -1 | 1): ColumnKey | undefined {
  return keys[keys.indexOf(key) + step];
}

/** The shown columns that fit in `available` pixels, in layout order, narrowed toward their minimums in `NARROW_ORDER` if they still do not. */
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

/** The grid tracks for `shown`, with a last one that takes what is left. */
export function trackTemplate(shown: ColumnLayout): string {
  return `${shown.map((column) => `${column.width}px`).join(" ")} minmax(0, 1fr)`;
}

export function serializeLayout(layout: ColumnLayout): string {
  return JSON.stringify({ version: 1, columns: layout });
}

/** `null` for text this version did not write: not JSON, another version, or a column twice or unknown. A column added since it was stored takes its default place at the end. */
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
