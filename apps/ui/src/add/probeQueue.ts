// The add dialog's probes, sent a few at a time. The engine answers the calls
// of one connection one after another (ARCHITECTURE §9.2: only
// `job.previewNames` is answered apart), so a probe sent while others are out
// only waits on the connection, ahead of whatever the window sends next, a
// Download or a Pause among them. Two out keep the engine busy (the next is
// there when one answers) while anything else waits behind one probe at most.
// A probe the person asked for goes before those of rows that just arrived.

/** Probes out at once. */
export const PROBES_AT_ONCE = 2;

type Send = () => Promise<unknown>;

export function createProbeQueue(limit = PROBES_AT_ONCE) {
  const asked = new Map<string, Send>();
  const later = new Map<string, Send>();
  let out = 0;
  const take = (): Send | undefined => {
    const [input, send] = asked.entries().next().value ?? later.entries().next().value ?? [];
    if (input !== undefined) {
      asked.delete(input);
      later.delete(input);
    }
    return send;
  };
  const pump = () => {
    for (let send = out < limit ? take() : undefined; send !== undefined; send = out < limit ? take() : undefined) {
      out += 1;
      void send().finally(() => {
        out -= 1;
        pump();
      });
    }
  };
  /** Forgets the row's probe if it has not been sent. */
  const drop = (input: string) => {
    asked.delete(input);
    later.delete(input);
  };
  return {
    /** Sends the row's probe once a place is free, in the place of any it was waiting with; `isAsked` puts it before the rows that just arrived. */
    send: (input: string, send: Send, isAsked: boolean) => {
      drop(input);
      (isAsked ? asked : later).set(input, send);
      pump();
    },
    drop,
    /** Sends nothing more, as when the dialog closes. */
    clear: () => {
      asked.clear();
      later.clear();
    },
  };
}
