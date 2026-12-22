// Job list selection (FEATURES §5 "Selection and keyboard"), as pure steps
// over the ids in display order.

export interface Selection {
  selected: ReadonlySet<string>;
  /** Where a Shift range starts. */
  anchor: string | null;
  /** The row the keyboard is on. */
  focus: string | null;
}

export const EMPTY: Selection = { selected: new Set(), anchor: null, focus: null };

export interface Modifiers {
  /** ⌘ on macOS, Ctrl elsewhere. */
  toggle: boolean;
  range: boolean;
}

function range(ids: readonly string[], from: string | null, to: string): Set<string> {
  const end = ids.indexOf(to);
  const start = from === null ? end : ids.indexOf(from);
  if (start < 0) {
    return new Set([to]);
  }
  const [low, high] = start < end ? [start, end] : [end, start];
  return new Set(ids.slice(low, high + 1));
}

export function click(selection: Selection, id: string, modifiers: Modifiers, ids: readonly string[]): Selection {
  if (modifiers.range) {
    return { selected: range(ids, selection.anchor, id), anchor: selection.anchor ?? id, focus: id };
  }
  if (modifiers.toggle) {
    const selected = new Set(selection.selected);
    if (!selected.delete(id)) {
      selected.add(id);
    }
    return { selected, anchor: id, focus: id };
  }
  return { selected: new Set([id]), anchor: id, focus: id };
}

/** A right-click keeps a selection that holds the row and otherwise selects just that row. */
export function contextTarget(selection: Selection, id: string): Selection {
  return selection.selected.has(id) ? { ...selection, focus: id } : { selected: new Set([id]), anchor: id, focus: id };
}

/** ↑/↓ move the selection; with Shift they extend it from the anchor. */
export function move(selection: Selection, step: -1 | 1, extend: boolean, ids: readonly string[]): Selection {
  if (ids.length === 0) {
    return selection;
  }
  const current = selection.focus === null ? -1 : ids.indexOf(selection.focus);
  const start = current < 0 ? (step === 1 ? 0 : ids.length - 1) : current + step;
  const next = ids[Math.min(ids.length - 1, Math.max(0, start))] as string;
  if (extend) {
    return { selected: range(ids, selection.anchor ?? next, next), anchor: selection.anchor ?? next, focus: next };
  }
  return { selected: new Set([next]), anchor: next, focus: next };
}

/** Home, End, and the page keys: the selection goes to `id`; with Shift it extends from the anchor. */
export function moveTo(selection: Selection, id: string, extend: boolean, ids: readonly string[]): Selection {
  if (extend) {
    return { selected: range(ids, selection.anchor ?? id, id), anchor: selection.anchor ?? id, focus: id };
  }
  return { selected: new Set([id]), anchor: id, focus: id };
}

export function selectAll(selection: Selection, ids: readonly string[]): Selection {
  return { selected: new Set(ids), anchor: selection.anchor, focus: selection.focus ?? ids[0] ?? null };
}

/** Drops ids that left the table. */
export function prune(selection: Selection, isPresent: (id: string) => boolean): Selection {
  const selected = new Set([...selection.selected].filter(isPresent));
  const keep = (id: string | null) => (id !== null && isPresent(id) ? id : null);
  return { selected, anchor: keep(selection.anchor), focus: keep(selection.focus) };
}
