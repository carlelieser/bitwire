// Which log levels the tab shows.

import { createSignal } from "solid-js";

import type { LogLevel } from "../engine/rpc.gen";
import { LEVELS } from "./logModel";

/** All levels at first; `toggle` shows a hidden level and hides a shown one. */
export function createLevels() {
  const [shown, setShown] = createSignal<ReadonlySet<LogLevel>>(new Set(LEVELS));
  const toggle = (level: LogLevel) => {
    const next = new Set(shown());
    if (!next.delete(level)) {
      next.add(level);
    }
    setShown(next);
  };
  return { shown, toggle };
}
