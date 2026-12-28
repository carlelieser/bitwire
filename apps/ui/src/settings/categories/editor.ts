// Every change replaces a whole list through `settings.patch`, as the engine takes them.

import { type Accessor, createMemo, createSignal } from "solid-js";

import { categoriesOf, type CategoryItem } from "../../categories/list";
import { reasonOf, type Refusal } from "../../engine/errors";
import type { EngineApi } from "../../engine/rpc.gen";
import { message } from "../../i18n";
import type { EngineSettingsStore } from "../engine";
import { type CategoryDraft, settingOf, withEntry, withoutEntry } from "./model";
import { newCategoryId } from "./rules";
import { aboutOther, LIST_KEYS, type ListKey, type Lists, type Problem } from "./problems";
import { type Change, createSender } from "./sending";

/** The most downloads one read of a category's downloads gives (`job.list` takes 1 to 1,000). */
export const COUNT_LIMIT = 1000;

/** The first page's count and whether more follow. A page of ids is never cut short for its bytes (ARCHITECTURE §9.2). */
export interface Count {
  count: number;
  isMore: boolean;
}

export async function countInCategory(api: EngineApi, id: string): Promise<Count> {
  const page = await api.jobList({ category: id, fields: "ids", limit: COUNT_LIMIT });
  return { count: page.ids?.length ?? 0, isMore: page.nextCursor !== undefined };
}

export interface SaveTarget {
  list: ListKey;
  id: string;
  isNew: boolean;
}

export interface CategoryEditor {
  items: Accessor<readonly CategoryItem[]>;
  downloadFolder: Accessor<string>;
  problems: Accessor<readonly Problem[]>;
  isEditable: (list: ListKey) => boolean;
  /** An environment variable, a flag, or the policy fixes the list: readable here, not changeable. */
  isLocked: (list: ListKey) => boolean;
  /** `true` when the engine took it. A category removed elsewhere since the sheet opened is not added back. */
  save: (target: SaveTarget, draft: CategoryDraft) => Promise<boolean>;
  remove: (item: CategoryItem) => Promise<string | undefined>;
  restoreBuiltin: () => Promise<Refusal | undefined>;
  clearProblems: () => void;
  /** Refusals about another category stay on its row. */
  dropProblemsOf: (id: string | undefined) => void;
  fail: (list: ListKey, id: string, error: unknown) => void;
}

const REMOVED_ELSEWHERE = message("settings-categories-removed-elsewhere");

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
    return problem === undefined ? undefined : message("settings-categories-not-removed", { name: item.name, about: aboutOther(problem) });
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
