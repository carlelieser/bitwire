// What the sidebar and the job list share: the selected view, kept across
// launches, the queues, the person's categories, and the live counts.

import { type Accessor, createMemo, createSignal } from "solid-js";

import type { CategorySetting, QueueView } from "../engine/rpc.gen";
import { type CategoryItem, categoryItems } from "../categories/list";
import type { Counts } from "./counts";
import { ALL, parseViewKey, resolveView, type View, viewKey } from "./views";

const STORAGE_KEY = "sidebar-view";

type ViewStorage = Pick<Storage, "getItem" | "setItem">;

/** The last view used, or All on the first launch and when what was stored means nothing. */
export function loadView(storage: ViewStorage): View {
  return parseViewKey(storage.getItem(STORAGE_KEY)) ?? ALL;
}

export function createSidebarState(storage: ViewStorage) {
  const [chosen, setChosen] = createSignal<View>(loadView(storage));
  const [queues, setQueues] = createSignal<readonly QueueView[] | null>(null);
  const [userCategories, setUserCategories] = createSignal<readonly CategorySetting[] | null>(null);
  const categories = createMemo<readonly CategoryItem[]>(() => categoryItems(userCategories() ?? []));
  const [counts, setCounts] = createSignal<Counts | null>(null);
  const view: Accessor<View> = createMemo(
    () => resolveView(chosen(), { queues: queues()?.map((queue) => queue.id) ?? null, categories: userCategories() === null ? null : categories().map((category) => category.id) }),
    ALL,
    { equals: (left, right) => viewKey(left) === viewKey(right) },
  );
  const select = (next: View) => {
    setChosen(next);
    storage.setItem(STORAGE_KEY, viewKey(next));
  };
  return {
    view,
    queues,
    /** The built-in categories and the person's; the person's are missing until the settings have loaded. */
    categories,
    counts,
    setQueues,
    setUserCategories,
    setCounts,
    select,
    /** Opens the view a stored key names; a key that names none changes nothing. */
    selectKey: (key: string) => {
      const named = parseViewKey(key);
      if (named !== undefined) {
        select(named);
      }
    },
  };
}

export type SidebarState = ReturnType<typeof createSidebarState>;
