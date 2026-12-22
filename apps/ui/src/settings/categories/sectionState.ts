// What the Categories section has open: the sheet, and the question about a
// removal or a restore.

import { type Accessor, createSignal } from "solid-js";

import type { CategoryItem } from "../../categories/list";
import type { EngineApi } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import { type CategoryEditor, countInCategory, createCategoryEditor } from "./editor";
import type { ListKey } from "./problems";

/** What a sheet is open for: a category, or a new one. */
export interface Editing {
  item?: CategoryItem | undefined;
}

export interface Removing {
  item: CategoryItem;
  count: number;
}

export interface SectionState {
  editor: CategoryEditor;
  editing: Accessor<Editing | undefined>;
  removing: Accessor<Removing | undefined>;
  isRestoring: Accessor<boolean>;
  itemsOf: (list: ListKey) => CategoryItem[];
  openSheet: (target: Editing) => void;
  closeSheet: () => void;
  askRemove: (item: CategoryItem) => Promise<void>;
  closeRemoval: () => void;
  setRestoring: (isRestoring: boolean) => void;
}

export function createSectionState(engine: EngineSettingsStore, api: EngineApi): SectionState {
  const editor = createCategoryEditor(engine);
  const [editing, setEditing] = createSignal<Editing>();
  const [removing, setRemoving] = createSignal<Removing>();
  const [isRestoring, setRestoring] = createSignal(false);
  const closeSheet = () => {
    editor.dropProblemsOf(editing()?.item?.id);
    setEditing(undefined);
  };
  const askRemove = async (item: CategoryItem) => {
    try {
      setRemoving({ item, count: await countInCategory(api, item.id) });
    } catch (error) {
      editor.fail("user", item.id, error);
    }
  };
  return {
    editor,
    editing,
    removing,
    isRestoring,
    itemsOf: (list) => editor.items().filter((item) => item.isBuiltin === (list === "builtin")),
    openSheet: setEditing,
    closeSheet,
    askRemove,
    closeRemoval: () => setRemoving(undefined),
    setRestoring,
  };
}
