// The sheet that adds or edits a category: name, extensions, folder (FEATURES
// §5 "Settings", Categories). A refusal by the engine shows under the field it
// is about, and stays until that field changes.

import { Show } from "solid-js";

import { Button, InlineAlert, Sheet } from "../../components";
import { isComposingKey } from "../../components/composition";
import { ExtensionsField, FolderField, NameField } from "./SheetFields";
import { type CategorySheetProps, createSheetState } from "./sheetState";

export type { CategorySheetProps } from "./sheetState";

export function CategorySheet(props: CategorySheetProps) {
  const state = createSheetState(props);
  const choose = async () => {
    const folder = await props.chooseFolder(state.draft().folder);
    if (folder !== null) {
      state.edit({ folder });
    }
  };
  const onKeyDown = (event: KeyboardEvent) => {
    const isField = event.target instanceof HTMLInputElement;
    if (event.key === "Enter" && isField && !event.defaultPrevented && !isComposingKey(event)) {
      event.preventDefault();
      void state.submit();
    }
  };
  const footer = (
    <>
      <Button onClick={() => props.onClose()}>Cancel</Button>
      <Button variant="primary" disabled={!state.canSave()} onClick={() => void state.submit()}>
        {props.item === undefined ? "Add" : "Save"}
      </Button>
    </>
  );
  return (
    <Sheet title={props.item === undefined ? "Add category" : `Edit ${props.item.name}`} width={480} isOpen={true} onClose={() => props.onClose()} footer={footer}>
      <div class="category-form" onKeyDown={onKeyDown}>
        <Show when={state.wholeProblem()}>{(text) => <InlineAlert severity="danger">{text()}</InlineAlert>}</Show>
        <Show when={state.otherProblem()}>{(text) => <InlineAlert severity="danger">{text()}</InlineAlert>}</Show>
        <NameField state={state} />
        <ExtensionsField state={state} />
        <FolderField state={state} downloadFolder={props.downloadFolder} onChoose={() => void choose()} />
      </div>
    </Sheet>
  );
}

