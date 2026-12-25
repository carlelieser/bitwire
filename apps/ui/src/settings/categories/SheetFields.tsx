// The sheet's three fields: name, extensions, folder.

import { Show } from "solid-js";

import { Button, FieldMessage, TagList } from "../../components";
import type { Words } from "../../i18n";
import { sharedExtensions } from "./rules";
import type { SheetState } from "./sheetState";

export function NameField(props: { state: SheetState }) {
  const problem = () => props.state.engineProblem("name") ?? props.state.shown("name");
  return (
    <div class="bw-field">
      <label for="category-name">Name</label>
      <input id="category-name" class="bw-input" spellcheck={false} value={props.state.draft().name} aria-invalid={problem() !== undefined} aria-describedby={problem() === undefined ? undefined : "category-name-message"} readOnly={props.state.isReadOnly()} onInput={(event) => props.state.edit({ name: event.currentTarget.value })} autofocus />
      <Show when={problem()}>{(text) => <FieldMessage id="category-name-message" severity="danger" text={text()} />}</Show>
    </div>
  );
}

const EXTENSIONS_HINT = "Without the dot, such as pdf. Press Enter or a comma to add.";

/** What is said under the extensions; nothing while they are only read, unless another category lists one of them. */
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
  return { severity: "info", text: `Also listed by ${listed}. The first category that matches a name takes it, yours before the built-in ones.` };
}

export function ExtensionsField(props: { state: SheetState }) {
  const message = () => extensionsMessage(props.state);
  return (
    <div class="bw-field">
      <span class="category-label">Extensions</span>
      <TagList label="Extensions" placeholder="pdf, docx" values={props.state.draft().extensions} disabled={props.state.isReadOnly()} isInvalid={message()?.severity === "danger"} describedBy={message() === undefined ? undefined : "category-extensions-message"} onChange={props.state.editTags} />
      <Show when={message()}>{(shown) => <FieldMessage id="category-extensions-message" severity={shown().severity} text={shown().text} />}</Show>
    </div>
  );
}

export function FolderField(props: { state: SheetState; downloadFolder: string; onChoose: () => void }) {
  const problem = () => props.state.engineProblem("folder") ?? props.state.pickProblem();
  const hint = () => {
    const name = props.state.draft().name.trim();
    return `Blank puts downloads in a folder${name === "" ? "" : ` named ${name}`} inside ${props.downloadFolder === "" ? "the download folder" : props.downloadFolder}.`;
  };
  return (
    <div class="bw-field">
      <label for="category-folder">Folder</label>
      <div class="category-folder">
        <input id="category-folder" class="bw-input" spellcheck={false} placeholder="Folder named after the category" value={props.state.draft().folder} readOnly={props.state.isReadOnly()} aria-invalid={problem() !== undefined} aria-describedby="category-folder-message" onInput={(event) => props.state.edit({ folder: event.currentTarget.value })} />
        <Button disabled={props.state.isReadOnly()} onClick={() => props.onChoose()}>Choose…</Button>
      </div>
      <FieldMessage id="category-folder-message" severity={problem() === undefined ? "info" : "danger"} text={problem() ?? hint()} />
    </div>
  );
}
