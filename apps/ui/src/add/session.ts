// Whether the add dialog is open, what it started with, and what has come
// for it since (FEATURES §5 "Add dialog").

import { createSignal } from "solid-js";

/** Text that arrived for a dialog that was already open; `id` tells one arrival from the next. */
export interface Arrival {
  id: number;
  text: string;
}

export function createAddSession() {
  const [initial, setInitial] = createSignal<string | null>(null);
  const [queue, setQueue] = createSignal<string | undefined>(undefined);
  const [arrival, setArrival] = createSignal<Arrival | undefined>(undefined);
  let arrivals = 0;
  /** `preset` selects that queue; any other way of opening leaves the dialog's own choice. */
  const open = (text: string, preset?: string) => {
    setQueue(preset);
    setInitial(text);
  };
  return {
    initial,
    queue,
    arrival,
    isOpen: () => initial() !== null,
    open,
    close: () => setInitial(null),
    /** Opens the dialog with `text`, or adds it to the dialog that is open. */
    offer: (text: string) => {
      if (initial() === null) {
        open(text);
      } else if (text.trim() !== "") {
        setArrival({ id: ++arrivals, text });
      }
    },
  };
}

export type AddSession = ReturnType<typeof createAddSession>;
