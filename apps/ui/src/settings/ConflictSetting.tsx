// **When a file already exists** (FEATURES §5 "Settings", Downloads). Overwrite
// moves files to the Trash for every add, so it says so and asks first.

import { createSignal, Show } from "solid-js";

import { ConfirmDialog, Select } from "../components";
import type { Problem } from "../engine/errors";
import type { SettingsView } from "../engine/rpc.gen";
import { message } from "../i18n";
import type { EngineSettingsStore } from "./engine";
import { Row } from "./Row";
import { conflictChoices } from "./values";

type Policy = SettingsView["storage.conflict"];

const KEY = "storage.conflict";
/** The select, which the question gives the focus back to: what had the focus when it opened was a list item that is gone. */
const TRIGGER_ID = `${KEY}-select`;

export const OVERWRITE_NOTE = "Overwrite moves an existing file with the same name to the Trash when a download completes.";

export function ConflictSetting(props: { engine: EngineSettingsStore; label: string }) {
  const [problem, setProblem] = createSignal<Problem>();
  const [isAsking, setAsking] = createSignal(false);
  const change = async (next: Policy) => setProblem(await props.engine.patch({ [KEY]: next }));
  // Enter chose it, and its keypress would still press the dialog's focused safe button if the dialog opened now.
  const ask = () => void setTimeout(() => setAsking(true), 0);
  const choose = (next: Policy) => (next === "overwrite" ? ask() : void change(next));
  const current = () => props.engine.view()?.[KEY];
  return (
    <Row label={props.label} messageId={`${KEY}-message`} problem={problem()} note={current() === "overwrite" ? OVERWRITE_NOTE : undefined} fixedBy={props.engine.fixedBy(KEY)}>
      <Show when={current()} fallback="—">
        {(value) => <Select<Policy> id={TRIGGER_ID} label={props.label} value={value()} options={conflictChoices(value())} disabled={!props.engine.isEditable(KEY)} onChange={choose} />}
      </Show>
      <Show when={isAsking()}>
        <ConfirmDialog
          title="Overwrite existing files?"
          body={`${OVERWRITE_NOTE} This applies to every download you add, including suggested names, quick add, and clipboard adds.`}
          keep="Keep current setting"
          confirm="Use Overwrite"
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
