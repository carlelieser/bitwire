import { type Accessor, createContext, createEffect, on, untrack, useContext } from "solid-js";

/** The Start failed screen covers the window without taking it down, so the person's work is still there when the engine is back. */
export interface Cover {
  isOn: Accessor<boolean>;
  /** Counts returns from Start failed: a question open then may no longer hold. */
  restarts: Accessor<number>;
}

export const NO_COVER: Cover = { isOn: () => false, restarts: () => 0 };

export const CoverContext = createContext<Cover>(NO_COVER);

export function useCover(): Cover {
  return useContext(CoverContext);
}

/** A menu, select or popover open when the cover appears stays closed afterwards, and focus returns to its opener. */
export function closeUnderCover(isOpen: () => boolean, close: () => void, opener: () => HTMLElement | null | undefined): void {
  const cover = useCover();
  let isClosedByCover = false;
  createEffect(
    on(
      cover.isOn,
      (isOn) => {
        if (isOn && untrack(isOpen)) {
          isClosedByCover = true;
          close();
        } else if (!isOn && isClosedByCover) {
          isClosedByCover = false;
          opener()?.focus();
        }
      },
      { defer: true },
    ),
  );
}
