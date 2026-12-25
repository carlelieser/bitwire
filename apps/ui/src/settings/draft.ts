// A field whose text applies on Enter or on leaving it (FEATURES §5
// "Settings"): an invalid or refused text stays visible with the reason until
// it is edited, and the value in effect does not change.

import { type Accessor, createSignal } from "solid-js";

import type { Problem } from "../engine/errors";
import { sentence, type Words } from "../i18n";
import type { Outcome } from "./engine";
import type { Checked } from "./values";

export interface DraftOptions<Value> {
  /** The value in effect, as text. */
  current: Accessor<string>;
  check: (text: string) => Checked<Value>;
  send: (value: Value) => Outcome;
  /** What a field that saves on another key than Enter says of a replaced change; the value in force by default. */
  supersededText?: () => Words;
}

export function createDraft<Value>(options: DraftOptions<Value>) {
  const [draft, setDraft] = createSignal<string>();
  const [refusal, setRefusal] = createSignal<Problem>();
  /** The text the engine refused for its value; it is not sent again until it is edited. A refusal that was not of the value (P-157) leaves it unset, so Enter or blur sends it again. */
  let refused: string | undefined;
  /** The text a newer change replaced (P-161): Enter sends it, leaving the field does not. */
  const [superseded, setSuperseded] = createSignal<string>();
  /** What the field says: a replaced change reads the value in force as it is now, as information. */
  const problem = (): Problem | undefined =>
    superseded() === undefined ? refusal() : { text: options.supersededText?.() ?? sentence("settings-superseded", { value: options.current() }), isUnknown: false, canRetry: false, isSuperseded: true };
  /** The text a refusal that judged no value left unsent: the stored value it is not yet, even when the section holds it as typed. */
  let unsent: string | undefined;
  const setProblem = (next: Problem | undefined) => (setSuperseded(undefined), setRefusal(next));
  /** Drops what was typed, such as after a reset or on `Esc`. */
  const clear = () => {
    refused = undefined;
    unsent = undefined;
    setDraft(undefined);
    setProblem(undefined);
  };
  let isSending = false;
  const send = async (text: string, value: Value) => {
    isSending = true;
    const answer = await options.send(value);
    isSending = false;
    refused = answer === undefined || answer.canRetry || answer.isSuperseded === true ? undefined : text;
    unsent = answer?.canRetry === true ? text : undefined;
    // A refused text stays in the field with the reason, until it is edited or `Esc` restores the saved value.
    setDraft(answer === undefined ? undefined : text);
    setProblem(answer);
    answer?.isSuperseded === true && setSuperseded(text);
  };
  /** Leaving the field sends what Enter would, except a text a newer change replaced. */
  const leave = (text: string) => (superseded() === undefined ? commit(text) : undefined);
  const commit = async (text: string) => {
    if (isSending || text === refused) {
      return;
    }
    if (text !== unsent && text.trim() === options.current()) {
      clear();
      return;
    }
    setDraft(text);
    const checked = options.check(text);
    if ("problem" in checked) {
      setProblem(checked.problem);
      return;
    }
    await send(text, checked.value);
  };
  const edit = (text: string) => {
    refused = undefined;
    unsent = undefined;
    setProblem(undefined);
    setDraft(text);
  };
  return { text: () => draft() ?? options.current(), problem, edit, commit, leave, clear };
}
