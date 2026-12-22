// Asking the engine what each row's name would become (`job.previewNames`),
// again after typing settles. The answer is advice: the add decides again, so
// a name that changed meanwhile is the add's to number. A preview that cannot
// be read leaves the rows without a line, as free space that cannot be read
// leaves the dialog without a warning.

import { type Accessor, createEffect, createMemo, createSignal, onCleanup } from "solid-js";

import { EngineError, reasonOf } from "../engine/errors";
import type { EngineApi, JobPreviewNamesParams, JobStateEvent, NamePreview } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";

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

/** A newer question on the connection, perhaps another window's, took this one's place before it ran (ARCHITECTURE §9.2): no answer, and nothing to show. */
function isSuperseded(error: unknown): boolean {
  return error instanceof EngineError && error.data?.kind === "superseded";
}

/** A question and the change of the dialog it was asked for. */
interface Asked {
  params: JobPreviewNamesParams;
  ticket: number;
}

/**
 * Sends one question at a time, so previews never pile up on the engine's
 * connection ahead of an add or a pause: one asked while another is out
 * waits, the newest replacing any that waits already, and goes when the
 * answer comes back, unless the dialog changed since.
 */
function createAsker(api: EngineApi, isCurrent: (ticket: number) => boolean, setState: (next: NameState) => void) {
  let isAsking = false;
  let waiting: Asked | undefined;
  const send = ({ params, ticket }: Asked) => {
    isAsking = true;
    const settle = (next: NameState) => isCurrent(ticket) && setState(next);
    api
      .jobPreviewNames(params)
      .then(
        (result) => settle(answered(params, result.names)),
        (error: unknown) => isSuperseded(error) || settle({ kind: "unavailable", reason: reasonOf(error) }),
      )
      .finally(() => {
        isAsking = false;
        const next = waiting;
        waiting = undefined;
        if (next !== undefined && isCurrent(next.ticket)) {
          send(next);
        }
      });
  };
  return (asked: Asked) => {
    if (isAsking) {
      waiting = asked;
    } else {
      send(asked);
    }
  };
}

/** Events after which an answer may be out of date: a job came or went, or changed, its name or folder among the rest, or finished, so its file took its name; or events were lost. */
function isNameEvent(notification: EngineNotification): boolean {
  switch (notification.method) {
    case "job.added":
    case "job.removed":
    case "job.updated":
    case "events.resync":
      return true;
    case "job.state":
      return (notification.params as JobStateEvent).job.state === "complete";
    default:
      return false;
  }
}

/** A new value at each engine event that can change a name's answer. */
export function createJobChanges(transport: Pick<EngineTransport, "listen">): Accessor<number> {
  const [count, setCount] = createSignal(0);
  onCleanup(transport.listen((notification) => isNameEvent(notification) && setCount((value) => value + 1)));
  return count;
}

/**
 * Asks about `question` after a pause, and again when it changes or when
 * `changes` does, whose value is a new one at each change of a setting, such
 * as the policy, or of the jobs. An answer to an earlier question is dropped,
 * and none is shown from a change until the next answer, so no row says a
 * name is safe that a change may have freed.
 */
export function createNamePreview(api: EngineApi, question: () => JobPreviewNamesParams | undefined, changes: () => unknown): Accessor<NameState> {
  const [state, setState] = createSignal<NameState>({ kind: "waiting" });
  let timer: ReturnType<typeof setTimeout> | undefined;
  let latest = 0;
  let isDisposed = false;
  const asked = createMemo(() => JSON.stringify(question() ?? null));
  const ask = createAsker(api, (ticket) => !isDisposed && ticket === latest, setState);
  createEffect(() => {
    changes();
    const params = JSON.parse(asked()) as JobPreviewNamesParams | null;
    clearTimeout(timer);
    latest += 1;
    const ticket = latest;
    setState({ kind: "waiting" });
    if (params !== null) {
      timer = setTimeout(() => ask({ params, ticket }), NAME_DELAY_MS);
    }
  });
  onCleanup(() => {
    isDisposed = true;
    clearTimeout(timer);
  });
  return state;
}
