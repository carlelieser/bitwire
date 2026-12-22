// The Categories section's state: the lists in effect, and what the last
// change the engine refused was about. Every change replaces a whole list
// through `settings.patch`, as the engine takes them.

import { type Accessor, createMemo, createSignal } from "solid-js";

import { categoriesOf, type CategoryItem } from "../../categories/list";
import { reasonOf } from "../../engine/errors";
import type { CategorySetting, EngineApi } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import { type CategoryDraft, settingOf, withEntry, withoutEntry } from "./model";
import { LIST_KEYS, type ListKey, type Lists, type Problem, problemOf } from "./problems";

const PAGE = 1000;

/** How many downloads are in the category, which a removal hands back to the rules. */
export async function countInCategory(api: EngineApi, id: string): Promise<number> {
  let count = 0;
  let cursor: string | undefined;
  do {
    const page = await api.jobList(cursor === undefined ? { category: id, limit: PAGE } : { category: id, limit: PAGE, cursor });
    count += page.jobs.length;
    cursor = page.nextCursor;
  } while (cursor !== undefined);
  return count;
}

export interface CategoryEditor {
  items: Accessor<readonly CategoryItem[]>;
  /** Where downloads of a category without a folder go. */
  downloadFolder: Accessor<string>;
  problems: Accessor<readonly Problem[]>;
  /** Whether the list can be changed now; a variable, a flag, or the policy may fix it. */
  isEditable: (list: ListKey) => boolean;
  /** Replaces the category of `id`, or adds one by that id; `true` when the engine took it. */
  save: (id: string, draft: CategoryDraft) => Promise<boolean>;
  remove: (id: string) => Promise<void>;
  /** Why the built-in list was not restored; `undefined` when it was. */
  restoreBuiltin: () => Promise<string | undefined>;
  /** Drops what the engine last refused. */
  clearProblems: () => void;
  /** Says why a count of the category's downloads could not be had. */
  fail: (list: ListKey, id: string, error: unknown) => void;
}

export function createCategoryEditor(engine: EngineSettingsStore): CategoryEditor {
  const [problems, setProblems] = createSignal<readonly Problem[]>([]);
  const live = createMemo(() => {
    const view = engine.view();
    return view === undefined ? undefined : categoriesOf(view);
  });
  const lists = (): Lists => ({
    builtin: engine.view()?.["categories.builtin"] ?? [],
    user: engine.view()?.["categories.user"] ?? [],
  });
  const send = async (list: ListKey, next: CategorySetting[]): Promise<boolean> => {
    const error = await engine.tryPatch({ [LIST_KEYS[list]]: next });
    setProblems(error === undefined ? [] : [problemOf(error, { ...lists(), [list]: next }, list)]);
    return error === undefined;
  };
  const save = (id: string, draft: CategoryDraft) => {
    const list: ListKey = lists().builtin.some((entry) => entry.id === id) ? "builtin" : "user";
    return send(list, withEntry(lists()[list], settingOf(id, draft)));
  };
  const remove = async (id: string) => void (await send("user", withoutEntry(lists().user, id)));
  const restoreBuiltin = async () => {
    const refusal = await engine.reset(["categories.builtin"]);
    setProblems([]);
    return refusal;
  };
  return {
    items: () => live()?.items ?? [],
    downloadFolder: () => live()?.downloadFolder ?? "",
    problems,
    isEditable: (list) => engine.isEditable(LIST_KEYS[list]),
    save,
    remove,
    restoreBuiltin,
    clearProblems: () => setProblems([]),
    fail: (list, id, error) => setProblems([{ list, id, text: reasonOf(error) }]),
  };
}
