// An invalid or refused text stays visible with the reason until it is edited,
// and the value in effect does not change.

import { type Accessor, createSignal } from "solid-js";

import type { Problem } from "../engine/errors";
import { sentence, type Words } from "../i18n";
import type { Outcome } from "./engine";
import type { Checked } from "./values";

export interface DraftOptions<Value> {
  current: Accessor<string>;
  check: (text: string) => Checked<Value>;
  send: (value: Value) => Outcome;
  /** For a field that saves on another key than Enter; the value in force by default. */
  supersededText?: () => Words;
}

export function createDraft<Value>(options: DraftOptions<Value>) {
  const [draft, setDraft] = createSignal<string>();
  const [refusal, setRefusal] = createSignal<Problem>();
  /** Not sent again until edited. A refusal that was not of the value leaves it unset, so Enter or blur sends it again. */
  let refused: string | undefined;
  /** The text a newer change replaced: Enter sends it, leaving the field does not. */
  const [superseded, setSuperseded] = createSignal<string>();
  const problem = (): Problem | undefined =>
    superseded() === undefined ? refusal() : { text: options.supersededText?.() ?? sentence("settings-superseded", { value: options.current() }), isUnknown: false, canRetry: false, isSuperseded: true };
  /** Unsent after a refusal that judged no value, even when the section holds it as typed. */
  let unsent: string | undefined;
  const setProblem = (next: Problem | undefined) => (setSuperseded(undefined), setRefusal(next));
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
    setDraft(answer === undefined ? undefined : text);
    setProblem(answer);
    answer?.isSuperseded === true && setSuperseded(text);
  };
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
