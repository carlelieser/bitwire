import { Show } from "solid-js";

import { Button, FieldMessage, TagList } from "../../components";
import { message } from "../../i18n";
import type { Words } from "../../i18n";
import { sharedExtensions } from "./rules";
import type { SheetState } from "./sheetState";

export function NameField(props: { state: SheetState }) {
  const problem = () => props.state.engineProblem("name") ?? props.state.shown("name");
  return (
    <div class="bw-field">
      <label for="category-name">{message("settings-categories-name-label")}</label>
      <input id="category-name" class="bw-input" spellcheck={false} value={props.state.draft().name} aria-invalid={problem() !== undefined} aria-describedby={problem() === undefined ? undefined : "category-name-message"} readOnly={props.state.isReadOnly()} onInput={(event) => props.state.edit({ name: event.currentTarget.value })} autofocus />
      <Show when={problem()}>{(text) => <FieldMessage id="category-name-message" severity="danger" text={text()} />}</Show>
    </div>
  );
}

const EXTENSIONS_HINT = message("settings-categories-extensions-hint");

function extensionsMessage(state: SheetState): { severity: "info" | "danger"; text: Words } | undefined {
  const problem = state.engineProblem("extensions") ?? state.tagProblem();
  if (problem !== undefined) {
    return { severity: "danger", text: problem };
  }
  const shared = sharedExtensions(state.draft().extensions, state.others());
  if (shared.length === 0) {
    return state.isReadOnly() ? undefined : { severity: "info", text: EXTENSIONS_HINT };
  }
  const listed = shared.map((other) => `${other.name} (${other.extensions.join(", ")})`).join("; ");
  return { severity: "info", text: message("settings-categories-also-listed", { listed }) };
}

export function ExtensionsField(props: { state: SheetState }) {
  const fieldMessage = () => extensionsMessage(props.state);
  return (
    <div class="bw-field">
      <span class="category-label">{message("settings-categories-extensions-label")}</span>
      <TagList label={message("settings-categories-extensions-label")} placeholder={message("settings-categories-extensions-placeholder")} values={props.state.draft().extensions} disabled={props.state.isReadOnly()} isInvalid={fieldMessage()?.severity === "danger"} describedBy={fieldMessage() === undefined ? undefined : "category-extensions-message"} onChange={props.state.editTags} />
      <Show when={fieldMessage()}>{(shown) => <FieldMessage id="category-extensions-message" severity={shown().severity} text={shown().text} />}</Show>
    </div>
  );
}

export function FolderField(props: { state: SheetState; downloadFolder: string; onChoose: () => void }) {
  const problem = () => props.state.engineProblem("folder") ?? props.state.pickProblem();
  const hint = () => {
    const name = props.state.draft().name.trim();
    return message(name === "" ? "settings-categories-folder-hint" : "settings-categories-folder-hint-named", { name, folder: props.downloadFolder === "" ? message("settings-categories-download-folder") : props.downloadFolder });
  };
  return (
    <div class="bw-field">
      <label for="category-folder">{message("settings-categories-folder-label")}</label>
      <div class="category-folder">
        <input id="category-folder" class="bw-input" spellcheck={false} placeholder={message("settings-categories-folder-placeholder")} value={props.state.draft().folder} readOnly={props.state.isReadOnly()} aria-invalid={problem() !== undefined} aria-describedby="category-folder-message" onInput={(event) => props.state.edit({ folder: event.currentTarget.value })} />
        <Button disabled={props.state.isReadOnly()} onClick={() => props.onChoose()}>{message("add-choose")}</Button>
      </div>
      <FieldMessage id="category-folder-message" severity={problem() === undefined ? "info" : "danger"} text={problem() ?? hint()} />
    </div>
  );
}
