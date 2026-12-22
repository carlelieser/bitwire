// The sheet that adds or edits a category: name, extensions, folder (FEATURES
// §5 "Settings", Categories). A refusal by the engine shows under the field it
// is about, and stays until that field changes.

import { createMemo, createSignal, Show } from "solid-js";

import type { CategoryItem } from "../../categories/list";
import { Button, FieldMessage, InlineAlert, Sheet, TagList } from "../../components";
import { isComposingKey } from "../../components/composition";
import type { SaveTarget } from "./editor";
import { type CategoryDraft, draftOf, draftProblems } from "./model";
import { aboutOther, isAboutCategory, type Leaf, type Problem } from "./problems";
import { applyTags, newCategoryId, sharedExtensions } from "./rules";

export interface CategorySheetProps {
  /** Absent for a new category. */
  item?: CategoryItem | undefined;
  /** Every category, to keep names apart and ids unique. */
  items: readonly CategoryItem[];
  /** Where a category without a folder of its own goes. */
  downloadFolder: string;
  problems: readonly Problem[];
  save: (target: SaveTarget, draft: CategoryDraft) => Promise<boolean>;
  /** The person changed a field, so what the engine refused no longer stands. */
  onEdit: () => void;
  chooseFolder: (current: string) => Promise<string | null>;
  onClose: () => void;
}

function createSheetState(props: CategorySheetProps) {
  const initial = draftOf(props.item);
  const [draft, setDraft] = createSignal<CategoryDraft>(initial);
  const [tagProblem, setTagProblem] = createSignal<string>();
  const [isSaving, setSaving] = createSignal(false);
  const others = () => props.items.filter((item) => item.id !== props.item?.id);
  const local = createMemo(() => draftProblems(draft(), others(), navigator.platform));
  const id = () => props.item?.id ?? newCategoryId(draft().name.trim(), new Set(props.items.map((item) => item.id)));
  const target = (): SaveTarget => ({ list: props.item?.isBuiltin === true ? "builtin" : "user", id: id(), isNew: props.item === undefined });
  const engineProblem = (leaf: Leaf) => props.problems.find((problem) => problem.leaf === leaf && problem.id === id())?.text;
  const wholeProblem = () => props.problems.find((problem) => problem.leaf === undefined && (problem.id === undefined || problem.id === id()))?.text;
  const otherProblem = () => {
    const found = props.problems.find((problem) => isAboutCategory(problem) && problem.id !== id());
    return found === undefined ? undefined : `Nothing was saved. ${aboutOther(found)} Close this sheet and fix it in its row.`;
  };
  const edit = (change: Partial<CategoryDraft>) => {
    props.onEdit();
    setTagProblem(undefined);
    setDraft({ ...draft(), ...change });
  };
  const editTags = (words: string[]) => {
    const tags = applyTags(words);
    edit({ extensions: tags.extensions });
    setTagProblem(tags.problem);
  };
  const shown = (field: "name" | "folder") => (draft()[field] === initial[field] ? undefined : local()[field]);
  const canSave = () => Object.keys(local()).length === 0 && !isSaving();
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
  return { draft, edit, editTags, tagProblem, shown, engineProblem, wholeProblem, otherProblem, others, canSave, submit };
}

type SheetState = ReturnType<typeof createSheetState>;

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

function NameField(props: { state: SheetState }) {
  const problem = () => props.state.engineProblem("name") ?? props.state.shown("name");
  return (
    <div class="bw-field">
      <label for="category-name">Name</label>
      <input id="category-name" class="bw-input" spellcheck={false} value={props.state.draft().name} aria-invalid={problem() !== undefined} aria-describedby={problem() === undefined ? undefined : "category-name-message"} onInput={(event) => props.state.edit({ name: event.currentTarget.value })} autofocus />
      <Show when={problem()}>{(text) => <FieldMessage id="category-name-message" severity="danger" text={text()} />}</Show>
    </div>
  );
}

const EXTENSIONS_HINT = "Without the dot, such as pdf. Press Enter or a comma to add.";

function extensionsMessage(state: SheetState): { severity: "info" | "danger"; text: string } {
  const problem = state.engineProblem("extensions") ?? state.tagProblem();
  if (problem !== undefined) {
    return { severity: "danger", text: problem };
  }
  const shared = sharedExtensions(state.draft().extensions, state.others());
  if (shared.length === 0) {
    return { severity: "info", text: EXTENSIONS_HINT };
  }
  const listed = shared.map((other) => `${other.name} (${other.extensions.join(", ")})`).join("; ");
  return { severity: "info", text: `Also listed by ${listed}. The first category that matches a name takes it, yours before the built-in ones.` };
}

function ExtensionsField(props: { state: SheetState }) {
  const message = () => extensionsMessage(props.state);
  return (
    <div class="bw-field">
      <span class="category-label">Extensions</span>
      <TagList label="Extensions" placeholder="pdf, docx" values={props.state.draft().extensions} isInvalid={message().severity === "danger"} describedBy="category-extensions-message" onChange={props.state.editTags} />
      <FieldMessage id="category-extensions-message" severity={message().severity} text={message().text} />
    </div>
  );
}

function FolderField(props: { state: SheetState; downloadFolder: string; onChoose: () => void }) {
  const problem = () => props.state.engineProblem("folder") ?? props.state.shown("folder");
  const hint = () => {
    const name = props.state.draft().name.trim();
    return `Blank puts downloads in a folder${name === "" ? "" : ` named ${name}`} inside ${props.downloadFolder === "" ? "the download folder" : props.downloadFolder}.`;
  };
  return (
    <div class="bw-field">
      <label for="category-folder">Folder</label>
      <div class="category-folder">
        <input id="category-folder" class="bw-input" spellcheck={false} placeholder="Folder named after the category" value={props.state.draft().folder} aria-invalid={problem() !== undefined} aria-describedby="category-folder-message" onInput={(event) => props.state.edit({ folder: event.currentTarget.value })} />
        <Button onClick={() => props.onChoose()}>Choose…</Button>
      </div>
      <FieldMessage id="category-folder-message" severity={problem() === undefined ? "info" : "danger"} text={problem() ?? hint()} />
    </div>
  );
}
