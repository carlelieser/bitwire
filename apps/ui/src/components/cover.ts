import { type Accessor, createContext, createEffect, on, untrack, useContext } from "solid-js";

/**
 * What covers a window that is kept under it: the Start failed screen. The window is not taken down, so what the person was
 * doing is still there when the engine is back (P-159); the layers it floated over the window hide meanwhile.
 */
export interface Cover {
  /** Whether the window is covered now. */
  isOn: Accessor<boolean>;
  /** How many times the engine has come back from Start failed: a question that was open then may no longer hold. */
  restarts: Accessor<number>;
}

export const NO_COVER: Cover = { isOn: () => false, restarts: () => 0 };

export const CoverContext = createContext<Cover>(NO_COVER);

export function useCover(): Cover {
  return useContext(CoverContext);
}

/**
 * A menu, select or popover that is open when the cover appears closes, and stays closed when the window is back; focus goes to the
 * control that opened it then (P-163, P-145), as the window was hidden when it would have.
 */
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
