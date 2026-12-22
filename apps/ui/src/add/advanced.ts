// Whether the add dialog's Advanced section is open, remembered across
// opens (FEATURES §5 "Add dialog": Remembered across opens).

import { createSignal } from "solid-js";

export const ADVANCED_KEY = "add-dialog-advanced";

export function createAdvancedState(storage: Pick<Storage, "getItem" | "setItem">) {
  const [isOpen, setOpen] = createSignal(storage.getItem(ADVANCED_KEY) === "open");
  const toggle = (next: boolean) => {
    setOpen(next);
    storage.setItem(ADVANCED_KEY, next ? "open" : "closed");
  };
  /** Opens it for a message in it, without changing what is remembered across opens. */
  const reveal = () => setOpen(true);
  return { isOpen, toggle, reveal };
}

export type AdvancedState = ReturnType<typeof createAdvancedState>;
