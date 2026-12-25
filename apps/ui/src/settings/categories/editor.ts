// The Categories section's state: the lists in effect, and what the last
// change the engine refused was about. Every change replaces a whole list
// through `settings.patch`, as the engine takes them.

import { type Accessor, createMemo, createSignal } from "solid-js";

import { categoriesOf, type CategoryItem } from "../../categories/list";
import { reasonOf, type Refusal } from "../../engine/errors";
import type { EngineApi } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import { type CategoryDraft, settingOf, withEntry, withoutEntry } from "./model";
import { newCategoryId } from "./rules";
import { aboutOther, LIST_KEYS, type ListKey, type Lists, type Problem } from "./problems";
import { type Change, createSender } from "./sending";

/** The most downloads one read of a category's downloads gives (`job.list` takes 1 to 1,000). */
export const COUNT_LIMIT = 1000;

/** How many downloads are in the category, which a removal hands back to the rules: what the first page holds, and whether there are more past it. The page is of ids, which the engine never ends early for their bytes, as it may a page of downloads (ARCHITECTURE §9.2). */
export interface Count {
  count: number;
  isMore: boolean;
}

export async function countInCategory(api: EngineApi, id: string): Promise<Count> {
  const page = await api.jobList({ category: id, fields: "ids", limit: COUNT_LIMIT });
  return { count: page.ids?.length ?? 0, isMore: page.nextCursor !== undefined };
}

/** What a sheet saves: a category of a list, which is new or already there. */
export interface SaveTarget {
  list: ListKey;
  id: string;
  isNew: boolean;
}

export interface CategoryEditor {
  items: Accessor<readonly CategoryItem[]>;
  /** Where downloads of a category without a folder go. */
  downloadFolder: Accessor<string>;
  problems: Accessor<readonly Problem[]>;
  /** Whether the list can be changed now; a variable, a flag, or the policy may fix it. */
  isEditable: (list: ListKey) => boolean;
  /** Whether a variable, a flag, or the policy fixes the list, so its categories can be read here and not changed. */
  isLocked: (list: ListKey) => boolean;
  /** Replaces the category of `target`, or adds it; `true` when the engine took it. A category removed elsewhere since the sheet opened is not added back, and says so. */
  save: (target: SaveTarget, draft: CategoryDraft) => Promise<boolean>;
  /** Why `item` was not removed, naming it; `undefined` when it was. */
  remove: (item: CategoryItem) => Promise<string | undefined>;
  /** Why the built-in list was not restored; `undefined` when it was. */
  restoreBuiltin: () => Promise<Refusal | undefined>;
  /** Drops what the engine last refused. */
  clearProblems: () => void;
  /** Drops what the engine refused about the list as a whole and about the category `id`, which a sheet closed on, or about one that is not listed (a new one); a refusal about another category stays on its row. */
  dropProblemsOf: (id: string | undefined) => void;
  /** Says why a count of the category's downloads could not be had. */
  fail: (list: ListKey, id: string, error: unknown) => void;
}

const REMOVED_ELSEWHERE = "This category was removed elsewhere.";

/** The change that saves `draft` as `target`, from the list in effect then. */
function savingChange(target: SaveTarget, draft: CategoryDraft, takenIds: () => ReadonlySet<string>): Change {
  return (current) => {
    const isListed = current.some((entry) => entry.id === target.id);
    if (!target.isNew && !isListed) {
      return { problem: { list: target.list, id: target.id, text: REMOVED_ELSEWHERE } };
    }
    const id = target.isNew && isListed ? newCategoryId(draft.name.trim(), takenIds()) : target.id;
    return { next: withEntry(current, settingOf(id, draft)) };
  };
}

function listsOf(engine: EngineSettingsStore): Lists {
  return { builtin: engine.view()?.["categories.builtin"] ?? [], user: engine.view()?.["categories.user"] ?? [] };
}

export function createCategoryEditor(engine: EngineSettingsStore): CategoryEditor {
  const [problems, setProblems] = createSignal<readonly Problem[]>([]);
  const live = createMemo(() => {
    const view = engine.view();
    return view === undefined ? undefined : categoriesOf(view);
  });
  const { send, inTurn } = createSender(engine, () => listsOf(engine), setProblems);
  const takenIds = () => new Set(live()?.items.map((item) => item.id));
  const save = async (target: SaveTarget, draft: CategoryDraft) => (await send(target.list, savingChange(target, draft, takenIds))) === undefined;
  const remove = async (item: CategoryItem) => {
    const problem = await send("user", (current) => ({ next: withoutEntry(current, item.id) }));
    return problem === undefined ? undefined : `${item.name} was not removed. ${aboutOther(problem)}`;
  };
  const dropProblemsOf = (id: string | undefined) => {
    const isListed = (other: string) => live()?.items.some((item) => item.id === other) === true;
    setProblems(problems().filter((problem) => problem.id !== undefined && problem.id !== id && isListed(problem.id)));
  };
  const restoreBuiltin = () =>
    inTurn("builtin", async () => {
      const refusal = await engine.reset(["categories.builtin"]);
      setProblems([]);
      return refusal;
    });
  return {
    items: () => live()?.items ?? [],
    downloadFolder: () => live()?.downloadFolder ?? "",
    problems,
    isEditable: (list) => engine.isEditable(LIST_KEYS[list]),
    isLocked: (list) => engine.fixedBy(LIST_KEYS[list]) !== undefined,
    save,
    remove,
    restoreBuiltin,
    clearProblems: () => setProblems([]),
    dropProblemsOf,
    fail: (list, id, error) => setProblems([{ list, id, text: reasonOf(error) }]),
  };
}
