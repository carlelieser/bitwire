// Asking the engine what each row's name would become (`job.previewNames`),
// again after typing settles. The answer is advice: the add decides again, so
// a name that changed meanwhile is the add's to number. A preview that cannot
// be read leaves the rows without a line, as free space that cannot be read
// leaves the dialog without a warning.

import { type Accessor, createEffect, createMemo, createSignal, onCleanup } from "solid-js";

import { reasonOf } from "../engine/errors";
import type { EngineApi, JobPreviewNamesParams, NamePreview } from "../engine/rpc.gen";

/** Typing settles this long before the dialog asks again. */
export const NAME_DELAY_MS = 300;

/** What the engine said of the rows' names, or why it said nothing; `waiting` while a question is open, so no row shows what an earlier one said. */
export type NameState =
  | { kind: "waiting" }
  | { kind: "known"; previews: ReadonlyMap<string, NamePreview> }
  | { kind: "unavailable"; reason: string };

/** The engine's answer for one row, if it has given one. */
export function previewOf(state: NameState, input: string): NamePreview | undefined {
  return state.kind === "known" ? state.previews.get(input) : undefined;
}

function answered(params: JobPreviewNamesParams, names: readonly NamePreview[]): NameState {
  const previews = new Map<string, NamePreview>();
  params.inputs.forEach((row, index) => {
    const name = names[index];
    if (name !== undefined) {
      previews.set(row.input, name);
    }
  });
  return { kind: "known", previews };
}

/**
 * Asks about `question` after a pause, and again when it changes or when
 * `settings` does, whose value is a new one at each change of a setting, such
 * as the policy. An answer to an earlier question is dropped.
 */
export function createNamePreview(api: EngineApi, question: () => JobPreviewNamesParams | undefined, settings: () => unknown): Accessor<NameState> {
  const [state, setState] = createSignal<NameState>({ kind: "waiting" });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let latest = 0;
  const asked = createMemo(() => JSON.stringify(question() ?? null));
  const ask = (params: JobPreviewNamesParams) => {
    const ticket = latest;
    const settle = (next: NameState) => ticket === latest && setState(next);
    api.jobPreviewNames(params).then(
      (result) => settle(answered(params, result.names)),
      (error: unknown) => settle({ kind: "unavailable", reason: reasonOf(error) }),
    );
  };
  createEffect(() => {
    settings();
    const params = JSON.parse(asked()) as JobPreviewNamesParams | null;
    clearTimeout(timer);
    latest += 1;
    setState({ kind: "waiting" });
    if (params !== null) {
      timer = setTimeout(() => ask(params), NAME_DELAY_MS);
    }
  });
  onCleanup(() => clearTimeout(timer));
  return state;
}
