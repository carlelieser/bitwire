// An engine refusal shows under the field it is about, and stays until that
// field changes.

import { Show } from "solid-js";

import { Button, InlineAlert, Prose, Sheet } from "../../components";
import { message } from "../../i18n";
import { isComposingKey } from "../../components/composition";
import { ExtensionsField, FolderField, NameField } from "./SheetFields";
import { type CategorySheetProps, createSheetState, type SheetState } from "./sheetState";

export type { CategorySheetProps } from "./sheetState";

function titleOf(props: CategorySheetProps): string {
  if (props.item === undefined) {
    return message("settings-categories-add");
  }
  return message(props.isReadOnly === true ? "settings-categories-view" : "settings-categories-edit", { name: props.item.name });
}

function Footer(props: { sheet: CategorySheetProps; state: SheetState }) {
  return (
    <Show
      when={props.sheet.isReadOnly !== true}
      fallback={
        <Button variant="primary" onClick={() => props.sheet.onClose()}>
          {message("plugins-close")}
        </Button>
      }
    >
      <Button onClick={() => props.sheet.onClose()}>{message("add-cancel")}</Button>
      <Button variant="primary" disabled={!props.state.canSave()} onClick={() => void props.state.submit()}>
        {props.sheet.item === undefined ? message("plugins-add") : message("edit-save")}
      </Button>
    </Show>
  );
}

export function CategorySheet(props: CategorySheetProps) {
  const state = createSheetState(props);
  const onKeyDown = (event: KeyboardEvent) => {
    const isField = event.target instanceof HTMLInputElement;
    if (event.key === "Enter" && isField && !event.defaultPrevented && !isComposingKey(event)) {
      event.preventDefault();
      void state.submit();
    }
  };
  return (
    <Sheet title={titleOf(props)} width={480} isOpen={true} onClose={() => props.onClose()} footer={<Footer sheet={props} state={state} />}>
      <div class="category-form" onKeyDown={onKeyDown}>
        <Show when={props.isReadOnly === true && props.fixedBy}>{(text) => <InlineAlert severity="info">{message("settings-categories-fixed-note", { text: text() })}</InlineAlert>}</Show>
        <Show when={state.wholeProblem()}>
          {(text) => (
            <InlineAlert severity={state.isWholeUnknown() ? "warning" : "danger"}>
              <Prose text={text()} />
            </InlineAlert>
          )}
        </Show>
        <Show when={state.otherProblem()}>
          {(text) => (
            <InlineAlert severity="danger">
              <Prose text={text()} />
            </InlineAlert>
          )}
        </Show>
        <NameField state={state} />
        <ExtensionsField state={state} />
        <FolderField state={state} downloadFolder={props.downloadFolder} onChoose={() => void state.chooseFolder()} />
      </div>
    </Sheet>
  );
}
