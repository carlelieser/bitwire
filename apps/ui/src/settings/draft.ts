// A field whose text applies on Enter or on leaving it (FEATURES §5
// "Settings"): an invalid or refused text stays visible with the reason until
// it is edited, and the value in effect does not change.

import { type Accessor, createSignal } from "solid-js";

import type { Problem } from "../engine/errors";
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
  const [problem, setProblem] = createSignal<Problem>();
  /** The text the engine refused for its value; it is not sent again until it is edited. A refusal that was not of the value (P-157) leaves it unset, so Enter or blur sends it again. */
  let refused: string | undefined;
  /** Drops what was typed, such as after a reset or on `Esc`. */
  const clear = () => {
    refused = undefined;
    setDraft(undefined);
    setProblem(undefined);
  };
  let isSending = false;
  const send = async (text: string, value: Value) => {
    isSending = true;
    const refusal = await options.send(value);
    isSending = false;
    refused = refusal === undefined || refusal.canRetry ? undefined : text;
    // A refused text stays in the field with the reason, until it is edited or `Esc` restores the saved value.
    setDraft(refusal === undefined ? undefined : text);
    setProblem(refusal);
  };
  const commit = async (text: string) => {
    if (isSending || text === refused) {
      return;
    }
    if (text.trim() === options.current()) {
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
    setProblem(undefined);
    setDraft(text);
  };
  return { text: () => draft() ?? options.current(), problem, edit, commit, clear };
}
