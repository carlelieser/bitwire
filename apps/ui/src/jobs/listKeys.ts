// What the job list's keys do (FEATURES §5 "Selection and keyboard"),
// including Home, End, the page keys, and select-all, which may reach rows
// whose ids are not read yet: the list reads the order through them first,
// a page of ids at a time, then selects.

import { type Accessor, createEffect, createSignal } from "solid-js";

import type { MenuAnchor } from "../components";
import { editableIds, isAvailable, type JobAction, openableIds } from "./actions";
import { rowAnchor } from "./anchors";
import { spaceActions } from "./commands";
import { type Jump, type KeyIntent, keyIntent } from "./keys";
import { reorderKey, stepMove } from "./rowOrder";
import type { RowMoves } from "./rowDrag";
import { move, moveTo, type Selection, selectAll } from "./selection";
import type { WithRows } from "./selectedRows";

export interface KeyTarget {
  isMac: boolean;
  isDimmed: () => boolean;
  selection: Accessor<Selection>;
  select: (next: Selection) => void;
  ids: Accessor<readonly string[]>;
  /** How many rows the list has in all, read or not. */
  extent: () => number;
  /** Whether the whole order is read, so the ids read are every row. */
  isComplete: () => boolean;
  /** Rows a page key moves by. */
  pageRows: () => number;
  /** Reads the order through this index. */
  reach: (index: number) => void;
  /** Runs an action on the rows of the jobs named, read from the engine where the list holds none. */
  withRows: WithRows;
  onAction: (action: JobAction, ids: string[], queue?: string) => void;
  onEnter: () => void;
  onMenu: (anchor: MenuAnchor) => void;
  reorder: RowMoves;
  /** An action that waits for a new query to place the selected jobs; a key or a click lets it go. */
  held?: HeldAction;
}

export interface HeldAction {
  isHolding: () => boolean;
  letGo: () => void;
}

/** Where a jump lands, as an index into the whole list. */
function targetOf(target: KeyTarget, to: Jump): number {
  const focus = target.selection().focus;
  const at = focus === null ? 0 : Math.max(0, target.ids().indexOf(focus));
  const index = { first: 0, last: target.extent() - 1, pageUp: at - target.pageRows(), pageDown: at + target.pageRows() }[to];
  return Math.min(target.extent() - 1, Math.max(0, index));
}

/** A key that waits for ids not read yet: a row to go to, or every row for select-all. */
type Wanted = { kind: "row"; index: number; extend: boolean } | { kind: "all" };

/**
 * Goes to a row, or selects every row, now or once the ids are read. The wait
 * ends without selecting when it is cancelled, the selection changes
 * meanwhile, or the list is read again from the top.
 */
function createJumps(target: KeyTarget) {
  const [pending, setPending] = createSignal<{ wanted: Wanted; from: Selection; read: number } | null>(null);
  /** The selection the key makes, once the ids it needs are read. */
  const landing = (wanted: Wanted): Selection | undefined => {
    const ids = target.ids();
    const isAllRead = target.isComplete() || ids.length >= target.extent();
    if (wanted.kind === "all") {
      return isAllRead ? selectAll(target.selection(), ids) : undefined;
    }
    const id = ids[Math.min(wanted.index, (target.isComplete() ? ids.length : target.extent()) - 1)];
    return id === undefined ? undefined : moveTo(target.selection(), id, wanted.extend, ids);
  };
  const land = (wanted: Wanted): boolean => {
    const next = landing(wanted);
    if (next !== undefined) {
      target.select(next);
    }
    return next !== undefined;
  };
  createEffect(() => {
    const waiting = pending();
    const isCancelled = waiting !== null && (target.selection() !== waiting.from || target.ids().length < waiting.read);
    if (waiting !== null && (isCancelled || land(waiting.wanted))) {
      setPending(null);
    }
  });
  const go = (wanted: Wanted, through: number) => {
    if (!land(wanted)) {
      setPending({ wanted, from: target.selection(), read: target.ids().length });
      target.reach(through);
    }
  };
  return {
    isWaiting: () => pending() !== null,
    cancel: () => setPending(null),
    jump: (to: Jump, extend: boolean) => {
      const index = targetOf(target, to);
      return index < 0 ? undefined : go({ kind: "row", index, extend }, index);
    },
    all: () => go({ kind: "all" }, target.extent() - 1),
  };
}

function run(target: KeyTarget, intent: KeyIntent, jumps: ReturnType<typeof createJumps>) {
  const selected = [...target.selection().selected];
  switch (intent.type) {
    case "move":
      return target.select(move(target.selection(), intent.step, intent.extend, target.ids()));
    case "jump":
      return jumps.jump(intent.to, intent.extend);
    case "select-all":
      return jumps.all();
    case "space":
      return target.isDimmed() ? undefined : target.withRows(selected, (rows) => spaceActions(rows).forEach((action) => target.onAction(action.command, action.ids)));
    case "enter":
      return target.onEnter();
    case "reveal":
      return target.withRows(selected, (rows) => target.onAction("reveal", openableIds(rows)));
    case "copy":
      return target.onAction("copy", selected);
    case "edit":
      return target.withRows(selected, (rows) => target.onAction("edit", editableIds(rows)));
    case "remove":
      return isAvailable("remove", target.isDimmed()) ? target.onAction("remove", selected) : undefined;
    case "menu": {
      const focus = target.selection().focus;
      const anchor = focus === null ? null : rowAnchor(focus);
      return anchor === null ? undefined : target.onMenu(anchor);
    }
  }
}

/** Keys that only change another key, which do not end a wait. */
const MODIFIERS: ReadonlySet<string> = new Set(["Shift", "Control", "Alt", "Meta"]);

/**
 * Alt+↑/↓ reorders, arrows and Home, End, and the page keys move, ⌘/Ctrl+A
 * selects all, Space pauses or resumes, ⌘/Ctrl+R reveals, Delete removes,
 * Shift+F10 opens the menu. While a key waits for ids, or an action for the
 * selected jobs to be placed, any other key, Escape among them, only ends the
 * wait and lets the action go, so none acts on the selection from before
 * it; `cancel` does so for a click.
 */
export function createKeyHandler(target: KeyTarget) {
  const jumps = createJumps(target);
  const onKeyDown = (event: KeyboardEvent) => {
    const step = target.reorder.isAllowed() ? reorderKey(event) : undefined;
    if (step !== undefined) {
      event.preventDefault();
      const params = stepMove(target.ids(), target.selection().selected, step);
      return params === undefined ? undefined : target.reorder.move(params);
    }
    const intent = keyIntent(event, target.isMac);
    if (intent !== undefined) {
      run(target, intent, jumps);
      event.preventDefault();
    }
  };
  /**
   * Heard on the grid itself, before the window's shortcuts on the document:
   * the key that ends a wait does nothing else, not even those; Tab still
   * moves the focus, so the grid never holds it.
   */
  const isHolding = () => target.held?.isHolding() ?? false;
  const cancel = () => (jumps.cancel(), target.held?.letGo());
  const onWaitKey = (event: KeyboardEvent) => {
    const isWaiting = jumps.isWaiting() || isHolding();
    if (!isWaiting || MODIFIERS.has(event.key)) {
      return;
    }
    cancel();
    if (event.key !== "Tab") {
      event.preventDefault();
      event.stopPropagation();
    }
  };
  return { onKeyDown, onWaitKey, isWaiting: jumps.isWaiting, cancel };
}
