// The answer is advice: the add decides again, so a name that changed
// meanwhile is the add's to number.

import { type Accessor, createEffect, createMemo, createSignal, onCleanup } from "solid-js";

import { EngineError, reasonOf } from "../engine/errors";
import type { EngineApi, JobPreviewNamesParams, JobStateEvent, RowPreview } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";

export const NAME_DELAY_MS = 300;

/** `waiting` while a question is open, so no row shows what an earlier one said. */
export type NameState =
  | { kind: "waiting" }
  | { kind: "known"; previews: ReadonlyMap<string, RowPreview> }
  | { kind: "unavailable"; reason: string };

export function previewOf(state: NameState, input: string): RowPreview | undefined {
  return state.kind === "known" ? state.previews.get(input) : undefined;
}

function answered(params: JobPreviewNamesParams, names: readonly RowPreview[]): NameState {
  const previews = new Map<string, RowPreview>();
  params.inputs.forEach((row, index) => {
    const name = names[index];
    if (name !== undefined) {
      previews.set(row.input, name);
    }
  });
  return { kind: "known", previews };
}

/** A newer question on the connection, perhaps another window's, took this one's place (ARCHITECTURE §9.2). */
function isSuperseded(error: unknown): boolean {
  return error instanceof EngineError && error.data?.kind === "superseded";
}

interface Asked {
  params: JobPreviewNamesParams;
  ticket: number;
}

/** One question at a time, so previews never pile up on the connection ahead of an add or a pause; the newest replaces one that waits. */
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

/** Events after which an answer may be out of date, including lost events. */
function isNameEvent(notification: EngineNotification): boolean {
  switch (notification.method) {
    case "job.added":
    case "job.removed":
    case "job.updated":
    case "events.resync":
      return true;
    case "job.state":
      return (notification.params as JobStateEvent).current === "complete";
    default:
      return false;
  }
}

export function createJobChanges(transport: Pick<EngineTransport, "listen">): Accessor<number> {
  const [count, setCount] = createSignal(0);
  onCleanup(transport.listen((notification) => isNameEvent(notification) && setCount((value) => value + 1)));
  return count;
}

/**
 * None is shown from a change until the next answer, so no row says a name is
 * safe that a change may have freed.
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
