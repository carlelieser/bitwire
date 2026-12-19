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
  const commit = async (text: string) => {
    if (text.trim() === options.current()) {
      clear();
      return;
    }
    const checked = options.check(text);
    if ("problem" in checked) {
      setDraft(text);
      setProblem(checked.problem);
      return;
    }
    setDraft(text);
    const refusal = await options.send(checked.value);
    setDraft(undefined);
    setProblem(refusal);
  };
  return { text: () => draft() ?? options.current(), problem, edit: setDraft, commit, clear };
}
