// The add dialog's probes, sent a few at a time. The engine answers the calls
// of one connection one after another (ARCHITECTURE §9.2: only
// `job.previewNames` is answered apart), so a probe sent while others are out
// only waits on the connection, ahead of whatever the window sends next, a
// Download or a Pause among them. Two out keep the engine busy (the next is
// there when one answers) while anything else waits behind one probe at most.
// A probe the person asked for goes first, then those of the rows in view.

/** Probes out at once. */
export const PROBES_AT_ONCE = 2;

type Send = () => Promise<unknown>;

/**
 * What goes next: a probe the person asked for, then one of a row in view
 * or selected, in the order the window gives them, then the others in the
 * order they came. A row that leaves the view keeps its place among those.
 */
function createTiers() {
  const asked = new Map<string, Send>();
  const listed = new Map<string, Send>();
  let inView: ReadonlySet<string> = new Set();
  /** The rows of `listed` in view, in the window's order. */
  let shown = new Set<string>();
  const drop = (input: string) => {
    asked.delete(input);
    listed.delete(input);
    shown.delete(input);
  };
  const first = (): string | undefined => asked.keys().next().value ?? shown.values().next().value ?? listed.keys().next().value;
  const take = (): Send | undefined => {
    const input = first();
    const send = input === undefined ? undefined : (asked.get(input) ?? listed.get(input));
    if (input !== undefined) {
      drop(input);
    }
    return send;
  };
  const put = (input: string, send: Send, isAsked: boolean) => {
    drop(input);
    (isAsked ? asked : listed).set(input, send);
    if (!isAsked && inView.has(input)) {
      shown.add(input);
    }
  };
  /** The rows in view are these now: work in proportion to them, not to the rows waiting. */
  const show = (inputs: readonly string[]) => {
    inView = new Set(inputs);
    shown = new Set(inputs.filter((input) => listed.has(input)));
  };
  const clear = () => {
    asked.clear();
    listed.clear();
    shown.clear();
  };
  return { take, put, drop, show, clear };
}

export function createProbeQueue(limit = PROBES_AT_ONCE) {
  const tiers = createTiers();
  let out = 0;
  const pump = () => {
    for (let send = out < limit ? tiers.take() : undefined; send !== undefined; send = out < limit ? tiers.take() : undefined) {
      out += 1;
      void send().finally(() => {
        out -= 1;
        pump();
      });
    }
  };
  return {
    /** Sends the row's probe once a place is free, in the place of any it was waiting with; `isAsked` puts it before every other. */
    send: (input: string, send: Send, isAsked: boolean) => {
      tiers.put(input, send, isAsked);
      pump();
    },
    /** Forgets the row's probe if it has not been sent. */
    drop: tiers.drop,
    /** The rows drawn in the list and the one selected, whose probes go before the other rows still waiting. */
    show: tiers.show,
    /** Sends nothing more, as when the dialog closes. */
    clear: tiers.clear,
  };
}
