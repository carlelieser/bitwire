// What the shell holds for a window to tell the person, taken only while
// the window is shown: a hidden or minimized window leaves it held, and
// takes it once shown, so nothing is told where no one sees it.

import { onWindowShown } from "./windowShown";

interface Source<Item> {
  /** The shell tells that something waits. */
  listen(listener: () => void): () => void;
  /** What waits; nothing waits afterwards. */
  take(): Promise<Item[]>;
}

/** Calls `show` with what waits: as the window starts, when the shell tells, and when the window is shown, each only while it is visible. */
export function followHeldWhileShown<Item>(source: Source<Item>, show: (items: Item[]) => void): () => void {
  const take = () => {
    if (document.visibilityState === "visible") {
      void source.take().then((items) => items.length > 0 && show(items));
    }
  };
  const stops = [source.listen(take), onWindowShown(take)];
  take();
  return () => stops.forEach((stop) => stop());
}
