// The controls for settings the engine keeps.

import { createEffect, createSignal, on, Show } from "solid-js";

import { isAbsoluteFolder } from "../add/model";
import { Button, Select, type SelectOption, Stepper } from "../components";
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
    <Row label={props.label} messageId={messageId} problem={draft.problem()}>
      <Stepper
        label={props.label}
        text={draft.text()}
        value={value()}
        min={props.min}
        max={props.max}
        disabled={!props.engine.isReady()}
        isInvalid={draft.problem() !== undefined}
        describedBy={draft.problem() === undefined ? undefined : messageId}
        onInput={draft.edit}
        onCommit={(text) => void draft.commit(text)}
      />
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
    <Row label={props.label} messageId={`${props.setting}-message`} problem={problem()}>
      <Show when={current()} fallback="—">
        {(value) => <Select<SettingsView[Key]> label={props.label} value={value() as SettingsView[Key]} options={props.options(value() as SettingsView[Key])} disabled={!props.engine.isReady()} onChange={(next) => void change(next)} />}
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
    <Row label={props.label} messageId={messageId} problem={draft.problem()}>
      <div class="setting-folder">
        <input
          class="bw-input"
          type="text"
          spellcheck={false}
          aria-label={props.label}
          aria-invalid={draft.problem() !== undefined}
          aria-describedby={draft.problem() === undefined ? undefined : messageId}
          disabled={!props.engine.isReady()}
          value={draft.text()}
          onInput={(event) => draft.edit(event.currentTarget.value)}
          onBlur={(event) => void draft.commit(event.currentTarget.value)}
          onKeyDown={(event) => event.key === "Enter" && void draft.commit(event.currentTarget.value)}
        />
        <Button disabled={!props.engine.isReady()} onClick={() => void choose()}>
          Choose…
        </Button>
      </div>
    </Row>
  );
}
