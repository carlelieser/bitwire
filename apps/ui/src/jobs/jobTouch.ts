// What an event changed in a job that a search can notice (ARCHITECTURE §9.2):
// the words it is read by, its state, its queue, and its total size. A date
// never changes, and progress alone moves none of them.

import type { JobView } from "../engine/rpc.gen";

export interface Touch {
  id: string;
  /** The second the job was added in, which finds it again among the jobs of that second. */
  createdAt: number;
  /** The name or the input: the query's words. */
  isName: boolean;
  isState: boolean;
  isQueue: boolean;
  /** The total size, as it becomes known or changes. */
  isSize: boolean;
}

/** What `after` changed of `before`; `undefined` when none of it. */
export function touchOf(before: JobView, after: JobView): Touch | undefined {
  const touch: Touch = {
    id: after.id,
    createdAt: after.createdAt,
    isName: before.name !== after.name || before.input !== after.input,
    isState: before.state !== after.state,
    isQueue: before.queue !== after.queue,
    isSize: before.totalBytes !== after.totalBytes,
  };
  return touch.isName || touch.isState || touch.isQueue || touch.isSize ? touch : undefined;
}
