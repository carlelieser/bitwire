// DESIGN §2.

import { onCleanup } from "solid-js";

import type { Scheduler } from "../engine/scheduler";

/** The dialog's own focus on opening would pass over the `autofocus` mark. */
export function focusMarked(event: Event, scheduler: Scheduler) {
  const marked = (event.currentTarget as HTMLElement).querySelector<HTMLElement>("[autofocus]");
  if (marked !== null) {
    event.preventDefault();
    // Later, so a closing menu's return of focus to its button comes first.
    scheduler.after(0, () => marked.focus());
  }
}

interface Opening {
  opener: Element | null;
  parent: Opening | undefined;
  isDisposed: boolean;
}

const openings: Opening[] = [];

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

function originOf(opening: Opening | undefined): HTMLElement | undefined {
  for (let step = opening; step !== undefined; step = step.parent) {
    if (step.opener instanceof HTMLElement && !isLost(step.opener)) {
      return step.opener;
    }
  }
  return undefined;
}

/** A dialog opened from script has no trigger to return to; the guard moves focus back only when it was lost, and says whether focus is now somewhere. */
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
