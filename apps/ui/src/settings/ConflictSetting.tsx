import { createSignal, Show } from "solid-js";

import { ConfirmDialog, Select } from "../components";
import type { Problem } from "../engine/errors";
import { BROWSER_SCHEDULER, type Scheduler } from "../engine/scheduler";
import type { SettingsView } from "../engine/rpc.gen";
import { message } from "../i18n";
import type { EngineSettingsStore } from "./engine";
import { Row } from "./Row";
import { conflictChoices } from "./values";

type Policy = SettingsView["storage.conflict"];

const KEY = "storage.conflict";
/** The dialog returns focus here: the list item that had it is gone once the question opens. */
const TRIGGER_ID = `${KEY}-select`;

export function overwriteNote(): string {
  return message("settings-overwrite-note");
}

export function ConflictSetting(props: { engine: EngineSettingsStore; label: string; scheduler?: Scheduler }) {
  const [problem, setProblem] = createSignal<Problem>();
  const [isAsking, setAsking] = createSignal(false);
  const change = async (next: Policy) => setProblem(await props.engine.patch({ [KEY]: next }));
  // Enter chose it, and its keypress would still press the dialog's focused safe button if the dialog opened now.
  const ask = () => void (props.scheduler ?? BROWSER_SCHEDULER).after(0, () => setAsking(true));
  const choose = (next: Policy) => (next === "overwrite" ? ask() : void change(next));
  const current = () => props.engine.view()?.[KEY];
  return (
    <Row label={props.label} messageId={`${KEY}-message`} problem={problem()} note={current() === "overwrite" ? overwriteNote() : undefined} fixedBy={props.engine.fixedBy(KEY)}>
      <Show when={current()} fallback="—">
        {(value) => <Select<Policy> id={TRIGGER_ID} label={props.label} value={value()} options={conflictChoices(value())} disabled={!props.engine.isEditable(KEY)} onChange={choose} />}
      </Show>
      <Show when={isAsking()}>
        <ConfirmDialog
          title={message("settings-overwrite-title")}
          body={message("settings-overwrite-body", { note: overwriteNote() })}
          keep={message("settings-keep-current-setting")}
          confirm={message("settings-use-overwrite")}
          busy={message("settings-overwriting")}
          isHeld={true}
          opener={() => document.getElementById(TRIGGER_ID)}
          onClose={() => setAsking(false)}
          onConfirm={() => props.engine.patch({ [KEY]: "overwrite" })}
        />
      </Show>
    </Row>
  );
}
