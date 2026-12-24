// What happens around the welcome flow, so the main window does not lose
// what asked for it meanwhile (P-103).

import { type Accessor, createEffect, createSignal, on, onCleanup } from "solid-js";

import { toasts } from "../components";
import type { SidebarState } from "../sidebar/state";
import type { View } from "../sidebar/views";
import type { Shell } from "../shell";
import type { WelcomeGate, WelcomeGateStore } from "./gate";

export const SET_UP_ELSEWHERE = "Bitwire was set up from another window, so setup closed.";

/** What `source` says before the main window shows is kept, the latest of it, and said again to the first listener once it does. */
function replaying<Value>(gate: Accessor<WelcomeGate>, source: (listener: (value: Value) => void) => () => void): (listener: (value: Value) => void) => () => void {
  const [early, setEarly] = createSignal<{ value: Value }>();
  createEffect(() => {
    if (gate() !== "window") {
      onCleanup(source((value) => setEarly({ value })));
    }
  });
  return (listener) => {
    const stop = source(listener);
    const held = early();
    if (held !== undefined) {
      setEarly(undefined);
      queueMicrotask(() => listener(held.value));
    }
    return stop;
  };
}

/** The shell for the main window: a request for the add dialog, a view or a job that came before the window was ready is made again once it is (P-103, P-109). */
export function replayEarlyRequests(shell: Shell, gate: Accessor<WelcomeGate>): Shell {
  return {
    ...shell,
    onAddDownload: replaying<void>(gate, shell.onAddDownload),
    onShowView: replaying<string>(gate, shell.onShowView),
    onShowJob: replaying<string>(gate, shell.onShowJob),
  };
}

/** The returned function runs `run` at once when the main window shows, and otherwise once, as the window shows. */
export function afterFlow(gate: Accessor<WelcomeGate>, run: () => void): () => void {
  const [isWaiting, setIsWaiting] = createSignal(false);
  createEffect(() => {
    if (gate() === "window" && isWaiting()) {
      setIsWaiting(false);
      run();
    }
  });
  return () => (gate() === "window" ? run() : setIsWaiting(true));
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

/** After the flow the window shows `landing`, chosen at once, so a view asked for during the flow, which the window is told of next, replaces it; and focus goes to its content, which a person who just finished setup has not been in yet. */
export function followLanding(sidebar: Pick<SidebarState, "select">, after: { landing: View | undefined; isAfterFlow: boolean }, content: () => HTMLElement | undefined): void {
  if (after.landing !== undefined) {
    sidebar.select(after.landing);
  }
  createEffect(() => after.isAfterFlow && content()?.focus());
}
