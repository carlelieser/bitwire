// The controls for settings the engine keeps.

import { createEffect, createSignal, on, Show } from "solid-js";

import { isAbsoluteFolder } from "../add/model";
import { Button, Select, type SelectOption, Stepper, Switch } from "../components";
import { isComposingKey } from "../components/composition";
import type { SettingsView } from "../engine/rpc.gen";
import { createDraft } from "./draft";
import type { EngineSettingsStore, SettingsKey } from "./engine";
import { Row } from "./Row";
import { wholeNumber } from "./values";

type KeysOf<Value> = { [Key in SettingsKey]: SettingsView[Key] extends Value ? Key : never }[SettingsKey];

export function NumberSetting(props: { engine: EngineSettingsStore; setting: KeysOf<number>; label: string; min: number; max: number }) {
  const value = () => props.engine.view()?.[props.setting] ?? props.min;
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
        value={value()}
        min={props.min}
        max={props.max}
        disabled={!props.engine.isEditable(props.setting)}
        isInvalid={draft.problem() !== undefined}
        describedBy={draft.problem() === undefined ? undefined : messageId}
        onInput={draft.edit}
        onCommit={(text) => void draft.commit(text)}
      />
    </Row>
  );
}

/** An engine setting that is on or off. */
export function EngineSwitchSetting(props: { engine: EngineSettingsStore; setting: KeysOf<boolean>; label: string }) {
  const [problem, setProblem] = createSignal<string>();
  const change = async (isOn: boolean) => setProblem(await props.engine.patch({ [props.setting]: isOn }));
  return (
    <Row label={props.label} messageId={`${props.setting}-message`} problem={problem()} fixedBy={props.engine.fixedBy(props.setting)}>
      <Switch label={props.label} isOn={props.engine.view()?.[props.setting] ?? false} disabled={!props.engine.isEditable(props.setting)} onChange={(isOn) => void change(isOn)} />
    </Row>
  );
}

export interface ChoiceSettingProps<Key extends KeysOf<string>> {
  engine: EngineSettingsStore;
  setting: Key;
  label: string;
  options: (current: SettingsView[Key]) => SelectOption<SettingsView[Key]>[];
}

export function ChoiceSetting<Key extends KeysOf<string>>(props: ChoiceSettingProps<Key>) {
  const [problem, setProblem] = createSignal<string>();
  const change = async (value: string) => setProblem(await props.engine.patch({ [props.setting]: value }));
  const current = () => props.engine.view()?.[props.setting];
  return (
    <Row label={props.label} messageId={`${props.setting}-message`} problem={problem()} fixedBy={props.engine.fixedBy(props.setting)}>
      <Show when={current()} fallback="—">
        {(value) => <Select<SettingsView[Key]> label={props.label} value={value() as SettingsView[Key]} options={props.options(value() as SettingsView[Key])} disabled={!props.engine.isEditable(props.setting)} onChange={(next) => void change(next)} />}
      </Show>
    </Row>
  );
}

export function FolderSetting(props: { engine: EngineSettingsStore; label: string; chooseFolder: (current: string) => Promise<string | null> }) {
  const draft = createDraft({
    current: () => props.engine.view()?.["storage.default_dir"] ?? "",
    check: (text) => (isAbsoluteFolder(text) ? { value: text.trim() } : { problem: "Enter a full path, starting from the drive or root folder." }),
    send: (folder) => props.engine.patch({ "storage.default_dir": folder }),
  });
  createEffect(on(props.engine.resets, draft.clear, { defer: true }));
  const choose = async () => {
    const folder = await props.chooseFolder(draft.text());
    if (folder !== null) {
      await draft.commit(folder);
    }
  };
  const messageId = "storage.default_dir-message";
  return (
    <Row label={props.label} messageId={messageId} problem={draft.problem()} fixedBy={props.engine.fixedBy("storage.default_dir")}>
      <div class="setting-folder">
        <input
          class="bw-input"
          type="text"
          spellcheck={false}
          aria-label={props.label}
          aria-invalid={draft.problem() !== undefined}
          aria-describedby={draft.problem() === undefined ? undefined : messageId}
          disabled={!props.engine.isEditable("storage.default_dir")}
          value={draft.text()}
          onInput={(event) => draft.edit(event.currentTarget.value)}
          onBlur={(event) => void draft.commit(event.currentTarget.value)}
          onKeyDown={(event) => event.key === "Enter" && !isComposingKey(event) && void draft.commit(event.currentTarget.value)}
        />
        <Button disabled={!props.engine.isEditable("storage.default_dir")} onClick={() => void choose()}>
          Choose…
        </Button>
      </div>
    </Row>
  );
}
