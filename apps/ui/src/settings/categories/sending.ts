// Sending a list to the engine, one at a time for each list: a change waits
// for the reply to the one before it, and is built from the list as that
// reply left it, not as the window showed when the person asked.

import type { CategorySetting } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import { LIST_KEYS, type ListKey, type Lists, type Problem, problemOf } from "./problems";

/** The list to send, made from the list in effect when it is the change's turn; or why there is nothing to send. */
export type Change = (current: readonly CategorySetting[]) => { next: CategorySetting[] } | { problem: Problem };

export interface Sender {
  /** Sends the list `change` makes; the refusal, or `undefined` when the engine took it. */
  send: (list: ListKey, change: Change) => Promise<Problem | undefined>;
  /** Runs `task` once what was started before it on `list` is done. */
  inTurn: <Result>(list: ListKey, task: () => Promise<Result>) => Promise<Result>;
}

export function createSender(engine: EngineSettingsStore, lists: () => Lists, show: (problems: readonly Problem[]) => void): Sender {
  const tails: Record<ListKey, Promise<unknown>> = { builtin: Promise.resolve(), user: Promise.resolve() };
  const inTurn: Sender["inTurn"] = (list, task) => {
    const turn = tails[list].then(task);
    tails[list] = turn.catch(() => undefined);
    return turn;
  };
  const send: Sender["send"] = (list, change) =>
    inTurn(list, async () => {
      const made = change(lists()[list]);
      const error = "problem" in made ? undefined : await engine.tryPatch({ [LIST_KEYS[list]]: made.next });
      const problem = "problem" in made ? made.problem : error === undefined ? undefined : problemOf(error, { ...lists(), [list]: made.next }, list);
      show(problem === undefined ? [] : [problem]);
      return problem;
    });
  return { send, inTurn };
}
