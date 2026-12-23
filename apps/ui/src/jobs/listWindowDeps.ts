// What the job list's window is given: the engine to read, the clock to wait
// on, and what to tell when its rows change.

import type { EngineApi } from "../engine/rpc.gen";
import type { Scheduler } from "../engine/scheduler";
import type { Meter } from "./listOrder";
import type { ListSizes } from "./listSizes";

export interface WindowDeps {
  api: EngineApi;
  scheduler: Scheduler;
  /** The order, a row, the count, or the phase changed. */
  onChange: () => void;
  /** A read from the top found the row the view was on, at this index. */
  onAnchor: (index: number) => void;
  /** Counts the work done on the order; none is counted by default. */
  meter?: Meter;
  /** How much is read and held at a time; FEATURES' sizes by default. */
  sizes?: ListSizes;
  /** An action that waited for the selected jobs to be placed was let go. */
  onLetGo?: () => void;
}
