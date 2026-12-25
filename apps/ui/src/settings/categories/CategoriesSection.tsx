// The Categories section (FEATURES §5 "Settings"): the built-in categories,
// which can be edited but not removed, and the person's own, which can be
// added, edited, and removed.

import { Show } from "solid-js";

import type { CategoryItem } from "../../categories/list";
import type { EngineApi } from "../../engine/rpc.gen";
import type { Section } from "../catalog";
import type { EngineSettingsStore } from "../engine";
import { BuiltinRow, UserRow } from "./CategoryRows";
import { CategorySheet } from "./CategorySheet";
import type { FolderPicker } from "../../shell";
import { RemoveDialog, RestoreDialog } from "./Dialogs";
import { createSectionState } from "./sectionState";

export interface CategoriesProps {
  engine: EngineSettingsStore;
  api: EngineApi;
  section: Section;
  chooseFolder: FolderPicker;
}

/** Who fixes the list `item` is in, when something does. */
function fixedByList(engine: EngineSettingsStore, item: CategoryItem | undefined): string | undefined {
  return item === undefined ? undefined : engine.fixedBy(item.isBuiltin ? "categories.builtin" : "categories.user");
}

export function CategoriesRows(props: CategoriesProps) {
  const state = createSectionState(props.engine, props.api);
  const { editor } = state;
  return (
    <>
      <Show when={props.section.settings.builtin}>{(label) => <BuiltinRow label={label()} engine={props.engine} state={state} />}</Show>
      <Show when={props.section.settings.user}>{(label) => <UserRow label={label()} engine={props.engine} state={state} />}</Show>
      <Show when={state.editing()} keyed>
        {(target) => <CategorySheet item={target.item} isReadOnly={target.isReadOnly === true} fixedBy={fixedByList(props.engine, target.item)} items={editor.items()} downloadFolder={editor.downloadFolder()} problems={editor.problems()} save={editor.save} onEdit={editor.clearProblems} chooseFolder={props.chooseFolder} onClose={state.closeSheet} />}
      </Show>
      <Show when={state.removing()} keyed>
        {(target) => <RemoveDialog target={target} editor={editor} onClose={state.closeRemoval} />}
      </Show>
      <Show when={state.isRestoring()}>
        <RestoreDialog editor={editor} fixedBy={props.engine.fixedBy("categories.user")} onClose={() => state.setRestoring(false)} />
      </Show>
    </>
  );
}
