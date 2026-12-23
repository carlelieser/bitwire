// Bulk actions on the selection in the model tests, given as the grid gives
// them: the selected rows taken, those the window lacks read by id, then
// Space's pause or resume, or Delete's removal, once a new query has placed
// the selection (FEATURES §5 "Selection and keyboard"). Once the step is
// settled each is held to what it must have sent: the commands for the
// selected jobs, every one the engine still has, and none other; nothing
// while the list was placing the selection; nothing at all once let go, or
// once the engine went away, which a read of its rows does not outlast.

import { expect } from "vitest";

import type { EngineApi } from "../engine/rpc.gen";
import { toasts } from "../components/toasts";
import { type Action, send, spaceActions } from "../jobs/commands";
import { oncePlaced } from "../jobs/hooks";
import { planRemoval, removalRequests } from "../jobs/removal";
import { createWithRows } from "../jobs/selectedRows";
import type { JobAction } from "../jobs/actions";
import type { Row } from "../jobs/table";
import { drained } from "./gatedList";
import type { ModelState, Operation } from "./listModel";

/** At most this many selected jobs are removed at once, so the list keeps jobs to work on. */
const MOST_REMOVED = 10;

/** A command and the ids it names, as sent to the engine. */
interface Sent {
  command: string;
  ids: string[];
}

interface GivenAction {
  kind: "space" | "remove";
  selected: ReadonlySet<string>;
  /** The ids of the rows it was given, `null` until they are all at hand. */
  rows: string[] | null;
  /** What the app sends for those rows. */
  expected: Sent[];
  sent: Sent[];
  /** The list let it go before it ran, or the engine went away first, as the read of its rows then fails: it must never run. */
  isLetGo: boolean;
  /** Given while the list placed the selection. */
  isWaited: boolean;
  /** It ran while the list was still placing the selection. */
  isEarly: boolean;
}

const given = new WeakMap<ModelState, GivenAction[]>();
/** Actions given while the list placed the selection that ran once it had, across the seeds. */
export const waited = { ran: 0 };

/** The list let go of the actions it held; one that has yet to run never does. */
export function noteLetGo(model: ModelState): void {
  given.get(model)?.forEach((action) => (action.isLetGo ||= action.rows !== null && action.sent.length === 0));
}

/** What the action sends for its rows: Space's commands, or Delete's removals, one for the finished jobs and one for the rest. */
function actionsOf(kind: GivenAction["kind"], rows: readonly Row[]): Sent[] {
  if (kind === "space") {
    return spaceActions(rows);
  }
  return removalRequests(planRemoval(rows), new Set()).map((request) => ({ command: "remove", ids: request.params.ids ?? [] }));
}

/**
 * Sends one command to the engine as the app does, noting it. It goes once
 * the answers already worked out are taken, as the engine's one connection
 * brings them before the events of a command sent after them.
 */
function sender(model: ModelState, action: GivenAction, window: ModelState["window"]) {
  return (command: JobAction, ids: string[]) => {
    if (window !== model.window) {
      action.isLetGo = true;
      return;
    }
    action.isEarly ||= window.isPlacing;
    action.sent.push({ command, ids });
    waited.ran += action.isWaited && action.sent.length === 1 ? 1 : 0;
    ids.forEach((id) => model.shifted.add(id));
    const engine = model.list.engine as unknown as EngineApi;
    const go = async () => void (command === "remove" ? await engine.jobRemove({ ids }) : await send(engine, { command: command as Action["command"], ids }));
    void drained(model.list, model.scheduler).then(go);
  };
}

/** Space, or Delete on a few, on the jobs selected now. */
export const bulkAction: Operation = (model) => {
  const selected = [...model.selected];
  if (selected.length === 0) {
    return;
  }
  const kind = selected.length <= MOST_REMOVED && model.random.next() < 0.3 ? "remove" : "space";
  const action: GivenAction = { kind, selected: new Set(selected), rows: null, expected: [], sent: [], isLetGo: false, isWaited: model.window.isPlacing, isEarly: false };
  given.set(model, [...(given.get(model) ?? []), action]);
  model.coverage.bulkActions += 1;
  const window = model.window;
  const run = oncePlaced(window, sender(model, action, window));
  createWithRows(model.list.api, (id) => window.row(id))(selected, (rows) => {
    action.rows = rows.map((row) => row.job.id);
    action.expected = actionsOf(kind, rows);
    action.expected.forEach((one) => run(one.command as JobAction, one.ids));
  });
};

/** Each action given this step sent what it must have, once nothing is left to read. */
export async function expectGiven(model: ModelState): Promise<void> {
  const actions = given.get(model) ?? [];
  given.set(model, []);
  const existing = new Set((await model.list.engine.jobList({ fields: "ids", limit: 1_000_000 })).ids ?? []);
  const isUnread = toasts.items.some((toast) => toast.message.startsWith("Bitwire couldn't read the selected downloads"));
  toasts.items.forEach((toast) => toasts.dismiss(toast.id));
  for (const action of actions) {
    expectSent(action, existing, isUnread);
  }
}

function expectSent(action: GivenAction, existing: ReadonlySet<string>, isUnread: boolean): void {
  if (action.rows === null) {
    expect([isUnread, action.sent], "an action whose rows were not all read is refused, sending nothing").toEqual([true, []]);
    return;
  }
  const rows = new Set(action.rows);
  expect(action.rows.filter((id) => !action.selected.has(id)), "it acts on no job that was not selected").toEqual([]);
  expect([...action.selected].filter((id) => existing.has(id) && !rows.has(id)), "it acts on every selected job the engine has").toEqual([]);
  expect(action.isEarly, "it waits while the list places the selection").toBe(false);
  expect(action.sent, action.isLetGo ? "an action the list let go never runs" : "it sends exactly the commands for the rows it was given").toEqual(action.isLetGo ? [] : action.expected);
}
