// What the Categories section has open: the sheet, and the question about a
// removal or a restore.

import { type Accessor, createSignal } from "solid-js";

import type { CategoryItem } from "../../categories/list";
import type { EngineApi } from "../../engine/rpc.gen";
import type { EngineSettingsStore } from "../engine";
import { type CategoryEditor, type Count, countInCategory, createCategoryEditor } from "./editor";
import type { ListKey } from "./problems";

/** What a sheet is open for: a category, or a new one. */
export interface Editing {
  item?: CategoryItem | undefined;
  /** The category is shown and cannot be changed, because its list is fixed. */
  isReadOnly?: boolean;
}

export interface Removing extends Count {
  item: CategoryItem;
}

export interface SectionState {
  editor: CategoryEditor;
  editing: Accessor<Editing | undefined>;
  removing: Accessor<Removing | undefined>;
  /** The category whose downloads are being counted, before its removal is asked. */
  counting: Accessor<string | undefined>;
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
  const [counting, setCounting] = createSignal<string>();
  const [isRestoring, setRestoring] = createSignal(false);
  const closeSheet = () => {
    editor.dropProblemsOf(editing()?.item?.id);
    setEditing(undefined);
  };
  const askRemove = async (item: CategoryItem) => {
    setCounting(item.id);
    try {
      setRemoving({ item, ...(await countInCategory(api, item.id)) });
    } catch (error) {
      editor.fail("user", item.id, error);
    } finally {
      setCounting(undefined);
    }
  };
  return {
    editor,
    editing,
    removing,
    counting,
    isRestoring,
    itemsOf: (list) => editor.items().filter((item) => item.isBuiltin === (list === "builtin")),
    openSheet: setEditing,
    closeSheet,
    askRemove,
    closeRemoval: () => setRemoving(undefined),
    setRestoring,
  };
}
