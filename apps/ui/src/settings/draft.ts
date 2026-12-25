// A field whose text applies on Enter or on leaving it (FEATURES §5
// "Settings"): an invalid text stays visible with the reason, and the value
// in effect does not change.

import { type Accessor, createSignal } from "solid-js";

import type { Outcome } from "./engine";
import type { Checked } from "./values";

export interface DraftOptions<Value> {
  /** The value in effect, as text. */
  current: Accessor<string>;
  check: (text: string) => Checked<Value>;
  send: (value: Value) => Outcome;
}

export function createDraft<Value>(options: DraftOptions<Value>) {
  const [draft, setDraft] = createSignal<string>();
  const [problem, setProblem] = createSignal<string>();
  /** Drops what was typed, such as after a reset. */
  const clear = () => {
    setDraft(undefined);
    setProblem(undefined);
  };
  let isSending = false;
  const send = async (value: Value) => {
    isSending = true;
    const refusal = await options.send(value);
    isSending = false;
    setDraft(undefined);
    setProblem(refusal);
  };
  /** Starts the change the text stands for, and answers its end; `undefined` when nothing was sent. */
  const begin = (text: string): Promise<void> | undefined => {
    if (isSending) {
      return undefined;
    }
    if (text.trim() === options.current()) {
      clear();
      return undefined;
    }
    setDraft(text);
    const checked = options.check(text);
    if ("problem" in checked) {
      setProblem(checked.problem);
      return undefined;
    }
    return send(checked.value);
  };
  const commit = async (text: string) => {
    await begin(text);
  };
  /** A number field's commit: `true` when the text was sent as a change, for the stepper to know a button press need not also step it. */
  const settle = (text: string): boolean => begin(text) !== undefined;
  return { text: () => draft() ?? options.current(), problem, edit: setDraft, commit, settle, clear };
}
