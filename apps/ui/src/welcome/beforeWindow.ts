// What happens around the welcome flow, so the main window does not lose
// what asked for it meanwhile (P-103).

import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

import { toasts } from "../components";
import type { SidebarState } from "../sidebar/state";
import type { View } from "../sidebar/views";
import type { Shell } from "../shell";
import type { WelcomeGate, WelcomeGateStore } from "./gate";

export const SET_UP_ELSEWHERE = "Bitwire was set up from another window, so setup closed.";

/** The shell for the main window: a request for the add dialog that came before the window was ready is made again once it is. */
export function replayEarlyAddRequests(shell: Shell, gate: Accessor<WelcomeGate>): Shell {
  const [isWaiting, setIsWaiting] = createSignal(false);
  createEffect(() => {
    if (gate() !== "window") {
      onCleanup(shell.onAddDownload(() => setIsWaiting(true)));
    }
  });
  return {
    ...shell,
    onAddDownload: (listener) => {
      const stop = shell.onAddDownload(listener);
      if (isWaiting()) {
        setIsWaiting(false);
        queueMicrotask(listener);
      }
      return stop;
    },
  };
}

/** Whether the main window follows the flow, and a toast when the flow closed because something else set the mark. */
export function followFlowEnd(welcome: WelcomeGateStore): Accessor<boolean> {
  const [hasFollowedFlow, setHasFollowedFlow] = createSignal(false);
  createEffect(
    on(welcome.gate, (now, before) => {
      if (before === "flow" && now === "window") {
        setHasFollowedFlow(true);
        if (!welcome.isEnding()) {
          toasts.show({ message: SET_UP_ELSEWHERE });
        }
      }
    }),
  );
  return hasFollowedFlow;
}

/** After the flow the window shows `landing`, and focus goes to its content, which a person who just finished setup has not been in yet. */
export function followLanding(sidebar: Pick<SidebarState, "select">, after: { landing: View | undefined; isAfterFlow: boolean }, content: () => HTMLElement | undefined): void {
  createEffect(() => after.isAfterFlow && content()?.focus());
  createEffect(() => {
    if (after.landing !== undefined) {
      sidebar.select(after.landing);
    }
  });
}
