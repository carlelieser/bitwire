// The controls for settings the engine keeps.

import { createEffect, createSignal, on, Show } from "solid-js";

import { Button, Select, type SelectOption, Stepper, Switch } from "../components";
import { isComposingKey } from "../components/composition";
import { type Problem, problemText } from "../engine/errors";
import type { SettingsView } from "../engine/rpc.gen";
import { message, plain } from "../i18n";
import { createFolderPick } from "../folderPick";
import type { FolderPicker } from "../shell";
import { createDraft } from "./draft";
import type { EngineSettingsStore, SettingsKey } from "./engine";
import { Row } from "./Row";
import { countShown, wholeNumber } from "./values";

type KeysOf<Value> = { [Key in SettingsKey]: SettingsView[Key] extends Value ? Key : never }[SettingsKey];

export function NumberSetting(props: { engine: EngineSettingsStore; setting: KeysOf<number>; label: string; min: number; max: number }) {
  const stored = () => props.engine.view()?.[props.setting] ?? props.min;
  const draft = createDraft({
    current: () => String(props.engine.view()?.[props.setting] ?? ""),
    check: (text) => wholeNumber(text, props.min, props.max),
    send: (count) => props.engine.patch({ [props.setting]: count }),
  });
  createEffect(on(props.engine.resets, draft.clear, { defer: true }));
  const messageId = `${props.setting}-message`;
  return (
    <Row label={props.label} messageId={messageId} problem={draft.problem()} fixedBy={props.engine.fixedBy(props.setting)}>
      <Stepper
        label={props.label}
        text={draft.text()}
        value={countShown(draft.text(), stored(), props.min, props.max)}
        min={props.min}
        max={props.max}
        disabled={!props.engine.isEditable(props.setting)}
        isInvalid={draft.problem() !== undefined}
        describedBy={draft.problem() === undefined ? undefined : messageId}
        isStepDeferred={true}
        onInput={draft.edit}
        onCommit={(text) => void draft.commit(text)}
        onLeave={(text) => void draft.leave(text)}
        onCancel={draft.clear}
      />
    </Row>
  );
}

/** An engine setting that is on or off. */
export function EngineSwitchSetting(props: {
  engine: EngineSettingsStore;
  setting: KeysOf<boolean>;
  label: string;
  /** Why the engine refused a change of this setting sent from elsewhere; shown under the switch while it has no refusal of its own. */
  refusal?: Problem | undefined;
  /** The person flipped the switch. */
  onEdit?: () => void;
}) {
  const [problem, setProblem] = createSignal<Problem>();
  const change = async (isOn: boolean) => (props.onEdit?.(), setProblem(await props.engine.patch({ [props.setting]: isOn })));
  return (
    <Row label={props.label} messageId={`${props.setting}-message`} problem={problem() ?? props.refusal} fixedBy={props.engine.fixedBy(props.setting)}>
      <Switch label={props.label} isOn={props.engine.view()?.[props.setting] ?? false} disabled={!props.engine.isEditable(props.setting)} onChange={(isOn) => void change(isOn)} />
    </Row>
  );
}

export interface ChoiceSettingProps<Key extends KeysOf<string>> {
  engine: EngineSettingsStore;
  setting: Key;
  label: string;
  options: (current: SettingsView[Key]) => SelectOption<SettingsView[Key]>[];
  /** Why the engine refused a change of this setting sent from elsewhere; shown under the select while it has no refusal of its own. */
  refusal?: Problem | undefined;
  /** The person chose a value. */
  onEdit?: () => void;
}

export function ChoiceSetting<Key extends KeysOf<string>>(props: ChoiceSettingProps<Key>) {
  const [problem, setProblem] = createSignal<Problem>();
  const change = async (value: string) => (props.onEdit?.(), setProblem(await props.engine.patch({ [props.setting]: value })));
  const current = () => props.engine.view()?.[props.setting];
  return (
    <Row label={props.label} messageId={`${props.setting}-message`} problem={problem() ?? props.refusal} fixedBy={props.engine.fixedBy(props.setting)}>
      <Show when={current()} fallback="—">
        {(value) => <Select<SettingsView[Key]> label={props.label} value={value() as SettingsView[Key]} options={props.options(value() as SettingsView[Key])} disabled={!props.engine.isEditable(props.setting)} onChange={(next) => void change(next)} />}
      </Show>
    </Row>
  );
}

export interface FolderSettingProps {
  engine: EngineSettingsStore;
  label: string;
  chooseFolder: FolderPicker;
  /** Told the row's message whenever it changes, `undefined` when there is none. */
  onProblem?: (problem: string | undefined) => void;
  /** Called, instead of refusing, when the field is emptied; the row then shows the value in effect again. */
  onEmptied?: () => void;
  /** Why the engine refused the folder held elsewhere; shown under the field, and the field takes the focus. */
  refusal?: string | undefined;
  /** The person typed in the field or chose a folder. */
  onEdit?: () => void;
}

export function FolderSetting(props: FolderSettingProps) {
  const draft = createDraft({
    current: () => props.engine.view()?.["storage.default_dir"] ?? "",
    check: (text) => (text.trim() === "" ? { problem: message("settings-folder-not-full") } : { value: text.trim() }),
    send: (folder) => props.engine.patch({ "storage.default_dir": folder }),
  });
  createEffect(on(props.engine.resets, draft.clear, { defer: true }));
  createEffect(() => props.onProblem?.(textOf(draft.problem())));
  const emptied = (text: string) => {
    const isEmptied = props.onEmptied !== undefined && text.trim() === "";
    isEmptied && (props.onEmptied?.(), draft.clear());
    return isEmptied;
  };
  const commit = async (text: string) => emptied(text) || (await draft.commit(text));
  const leave = async (text: string) => emptied(text) || (await draft.leave(text));
  const pick = createFolderPick("settings-folder-not-unicode");
  const choose = () => pick.choose(props.chooseFolder, draft.text(), (folder) => (props.onEdit?.(), commit(folder)));
  const edit = (text: string) => (pick.clear(), props.onEdit?.(), draft.edit(text));
  const cancel = () => (pick.clear(), draft.clear());
  const problem = () => draft.problem() ?? pick.problem() ?? props.refusal;
  /** No folder is set, and the system's own can't be used (P-146). */
  const unusable = () => (props.engine.view()?.defaultDirUnusable === true && draft.text() === "" ? message("settings-system-folder-not-unicode") : undefined);
  return (
    <Row label={props.label} messageId={FOLDER_MESSAGE_ID} problem={problem()} note={unusable()} fixedBy={props.engine.fixedBy("storage.default_dir")}>
      <div class="setting-folder">
        <FolderInput label={props.label} text={draft.text()} problem={problem()} refusal={props.refusal} isDisabled={!props.engine.isEditable("storage.default_dir")} onEdit={edit} onCommit={(text) => void commit(text)} onLeave={(text) => void leave(text)} onCancel={cancel} />
        <Button disabled={!props.engine.isEditable("storage.default_dir")} onClick={() => void choose()}>
          Choose…
        </Button>
      </div>
    </Row>
  );
}

const FOLDER_MESSAGE_ID = "storage.default_dir-message";

const textOf = (problem: Problem | undefined): string | undefined => (problem === undefined ? undefined : plain(problemText(problem)));

interface FolderInputProps {
  label: string;
  text: string;
  /** The message under the field, which the field points to. */
  problem: Problem | undefined;
  /** A refusal of the folder held elsewhere: the field takes the focus when it appears. */
  refusal: string | undefined;
  isDisabled: boolean;
  onEdit: (text: string) => void;
  onCommit: (text: string) => void;
  onLeave: (text: string) => void;
  /** Esc: the saved folder comes back. */
  onCancel: () => void;
}

function FolderInput(props: FolderInputProps) {
  let input: HTMLInputElement | undefined;
  createEffect(() => props.refusal !== undefined && input?.focus());
  return (
    <input
      ref={input}
      class="bw-input"
      type="text"
      spellcheck={false}
      aria-label={props.label}
      aria-invalid={props.problem !== undefined}
      aria-describedby={props.problem === undefined ? undefined : FOLDER_MESSAGE_ID}
      disabled={props.isDisabled}
      value={props.text}
      onInput={(event) => props.onEdit(event.currentTarget.value)}
      onBlur={(event) => props.onLeave(event.currentTarget.value)}
      onKeyDown={(event) => {
        if (isComposingKey(event)) {
          return;
        }
        if (event.key === "Enter") {
          props.onCommit(event.currentTarget.value);
        } else if (event.key === "Escape") {
          props.onCancel();
        }
      }}
    />
  );
}
