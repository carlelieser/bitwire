// Where a sheet puts focus when it opens, and where a dialog gives it back (DESIGN §2).

import { onCleanup } from "solid-js";

/**
 * Focuses the field marked `autofocus`, else leaves the dialog to focus the
 * first one: the dialog's own focus on opening would pass over the mark.
 */
export function focusMarked(event: Event) {
  const marked = (event.currentTarget as HTMLElement).querySelector<HTMLElement>("[autofocus]");
  if (marked !== null) {
    event.preventDefault();
    // Later, as the dialog's own focus would be, so a closing menu's return
    // of focus to its button comes first.
    setTimeout(() => marked.focus(), 0);
  }
}

interface Opening {
  opener: Element | null;
  /** The dialog this one opened as, or from, when the focus was in a dialog or already lost. */
  parent: Opening | undefined;
  /** Its component is gone, though it may still be handing the focus back. */
  isDisposed: boolean;
}

/** Dialogs opened and not yet closed, the latest last. */
const openings: Opening[] = [];

/** A dialog that opens as the last one is disposed finds it here, and drops the ones that never handed the focus back. */
function enter(opening: Opening): void {
  const live = openings.filter((other) => !other.isDisposed);
  openings.splice(0, openings.length, ...live, opening);
}

function isLost(active: Element | null): boolean {
  return active === null || active === document.body || !active.isConnected;
}

function isInDialog(active: Element | null): boolean {
  return active?.closest('[role="dialog"], [role="alertdialog"]') != null;
}

/** The control a person came from: the opener itself, or when it is gone, that of the dialog it was in. */
function originOf(opening: Opening | undefined): HTMLElement | undefined {
  for (let step = opening; step !== undefined; step = step.parent) {
    if (step.opener instanceof HTMLElement && !isLost(step.opener)) {
      return step.opener;
    }
  }
  return undefined;
}

/**
 * Remembers what has focus now and returns the one guard that gives it back
 * when the dialog closes, for a dialog opened from script has no trigger of
 * its own to return to. The guard moves the focus only when it was lost, and
 * only to an opener still on the page: the one given, else the one remembered,
 * else, for a dialog opened as another closed, the control that dialog came
 * from. It says whether the focus is now somewhere: false when it was lost
 * and nothing is there to take it.
 */
export function rememberOpener(): (preferred?: HTMLElement | null) => boolean {
  const active = document.activeElement;
  const isChained = isLost(active) || isInDialog(active);
  const opening: Opening = { opener: active, parent: isChained ? openings.at(-1) : undefined, isDisposed: false };
  enter(opening);
  onCleanup(() => (opening.isDisposed = true));
  return (preferred) => {
    const index = openings.indexOf(opening);
    if (index >= 0) {
      openings.splice(index, 1);
    }
    if (!isLost(document.activeElement)) {
      return true;
    }
    const target = preferred?.isConnected === true ? preferred : originOf(opening);
    target?.focus();
    return target !== undefined;
  };
}
