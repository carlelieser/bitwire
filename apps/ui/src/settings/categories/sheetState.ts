// What the category sheet holds while it is open: the draft, what is wrong
// with it, and saving it.

import { createMemo, createSignal } from "solid-js";

import type { CategoryItem } from "../../categories/list";
import { createFolderPick } from "../../folderPick";
import type { FolderPicker } from "../../shell";
import type { SaveTarget } from "./editor";
import { type CategoryDraft, draftOf, draftProblems } from "./model";
import type { Problem } from "./problems";
import { applyTags, newCategoryId } from "./rules";
import { sheetProblems } from "./sheetProblems";

export interface CategorySheetProps {
  /** Absent for a new category. */
  item?: CategoryItem | undefined;
  /** Every category, to keep names apart and ids unique. */
  items: readonly CategoryItem[];
  /** Where a category without a folder of its own goes. */
  downloadFolder: string;
  problems: readonly Problem[];
  /** The category is shown to be read: nothing in the sheet changes it. */
  isReadOnly?: boolean;
  /** Who fixes the category's list, when something does. */
  fixedBy?: string | undefined;
  save: (target: SaveTarget, draft: CategoryDraft) => Promise<boolean>;
  /** The person changed a field, so what the engine refused no longer stands. */
  onEdit: () => void;
  chooseFolder: FolderPicker;
  onClose: () => void;
}

export function createSheetState(props: CategorySheetProps) {
  const initial = draftOf(props.item);
  const [draft, setDraft] = createSignal<CategoryDraft>(initial);
  const [tagProblem, setTagProblem] = createSignal<string>();
  const [isSaving, setSaving] = createSignal(false);
  const others = () => props.items.filter((item) => item.id !== props.item?.id);
  const local = createMemo(() => draftProblems(draft(), others()));
  const id = () => props.item?.id ?? newCategoryId(draft().name.trim(), new Set(props.items.map((item) => item.id)));
  const target = (): SaveTarget => ({ list: props.item?.isBuiltin === true ? "builtin" : "user", id: id(), isNew: props.item === undefined });
  const { engineProblem, wholeProblem, isWholeUnknown, otherProblem } = sheetProblems(() => props.problems, id);
  const pick = createFolderPick("settings-folder-not-unicode");
  const edit = (change: Partial<CategoryDraft>) => {
    props.onEdit();
    setTagProblem(undefined);
    "folder" in change && pick.clear();
    setDraft({ ...draft(), ...change });
  };
  const chooseFolder = () => pick.choose(props.chooseFolder, draft().folder, (folder) => edit({ folder }));
  const editTags = (words: string[]) => {
    const tags = applyTags(words);
    edit({ extensions: tags.extensions });
    setTagProblem(tags.problem);
  };
  const shown = (field: "name") => (draft()[field] === initial[field] ? undefined : local()[field]);
  const canSave = () => Object.keys(local()).length === 0 && !isSaving() && props.isReadOnly !== true;
  const submit = async () => {
    if (!canSave()) {
      return;
    }
    setSaving(true);
    try {
      if (await props.save(target(), draft())) {
        props.onClose();
      }
    } finally {
      setSaving(false);
    }
  };
  return { isReadOnly: () => props.isReadOnly === true, draft, edit, chooseFolder, pickProblem: pick.problem, editTags, tagProblem, shown, engineProblem, wholeProblem, isWholeUnknown, otherProblem, others, canSave, submit };
}

export type SheetState = ReturnType<typeof createSheetState>;

