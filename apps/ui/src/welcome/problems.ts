// What a step's controls say is wrong with the text they hold, by control.

import { createSignal } from "solid-js";

export function createProblems() {
  const [problems, setProblems] = createSignal<Record<string, string>>({});
  return {
    /** Whether any control holds text that fails its check. */
    isHeld: () => Object.keys(problems()).length > 0,
    /** `undefined` says the control's text is fine. */
    report: (id: string, problem: string | undefined) =>
      setProblems((held) => {
        const { [id]: _dropped, ...rest } = held;
        return problem === undefined ? rest : { ...rest, [id]: problem };
      }),
    clear: () => setProblems({}),
  };
}
