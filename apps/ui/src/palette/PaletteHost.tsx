import { createSignal, onCleanup } from "solid-js";

import { buildSources, type PaletteContext } from "./commands";
import type { Item } from "./model";
import { Palette } from "./Palette";
import { loadRecent, remember } from "./recent";

/** ⌘K or Ctrl+K, unless something else already holds the window. */
export function createPaletteShortcut(isMac: boolean, toggle: () => void) {
  const onKey = (event: KeyboardEvent) => {
    const isModifier = isMac ? event.metaKey : event.ctrlKey;
    if (event.key.toLowerCase() === "k" && isModifier && !event.altKey && !event.shiftKey) {
      event.preventDefault();
      toggle();
    }
  };
  document.addEventListener("keydown", onKey);
  onCleanup(() => document.removeEventListener("keydown", onKey));
}

/** A sheet or dialog already holds the window; the palette waits for it to close. */
const isDialogShowing = () => document.querySelector('[role="dialog"], [role="alertdialog"]') !== null;

/** The palette and its shortcut; choosing an item closes it, then runs the item. */
export function PaletteHost(props: { context: () => PaletteContext }) {
  const [isOpen, setOpen] = createSignal(false);
  const [recent, setRecent] = createSignal(loadRecent(localStorage));
  createPaletteShortcut(props.context().isMac, () => setOpen((open) => (open ? false : !isDialogShowing())));
  const choose = (item: Item) => {
    setOpen(false);
    if (item.group === "Commands" || item.group === "Recent") {
      remember(localStorage, item.id);
      setRecent(loadRecent(localStorage));
    }
    // After the palette has given focus back, so what the item opens remembers
    // the control that had it, not the palette's field.
    setTimeout(item.run, 0);
  };
  return <Palette isOpen={isOpen()} onClose={() => setOpen(false)} sources={() => buildSources(props.context())} recent={recent} onChoose={choose} />;
}
