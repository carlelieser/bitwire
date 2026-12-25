// What happens around the welcome flow, so the main window does not lose
// what asked for it meanwhile (P-103).

import { type Accessor, createComputed, createEffect, createSignal, on, onCleanup } from "solid-js";

import { toasts } from "../components";
import { message } from "../i18n";
import type { SidebarState } from "../sidebar/state";
import { ALL, type View } from "../sidebar/views";
import type { Shell } from "../shell";
import type { WelcomeGate, WelcomeGateStore } from "./gate";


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

/** Tells the shell while the flow is the window's content, so what the tray and the menu ask for waits there for its end (#401). A page that starts again tells it again if the flow shows. */
export function reportSetupState(shell: Pick<Shell, "setupState">, gate: Accessor<WelcomeGate>): void {
  createEffect(() => {
    if (gate() === "flow") {
      shell.setupState(true);
      onCleanup(() => shell.setupState(false));
    }
  });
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

/** The window the flow ended in: whether it follows the flow, where it lands (the first run's every ending lands on All, P-111; a re-run's lands where the person was, so it names no view; a request held during the flow decides otherwise, as it is carried out after), and a toast when the flow closed because something else set the mark. */
export function followFlowEnd(welcome: WelcomeGateStore): { isAfterFlow: Accessor<boolean>; landing: Accessor<View | undefined> } {
  const [hasFollowedFlow, setHasFollowedFlow] = createSignal(false);
  const [landing, setLanding] = createSignal<View>();
  /** Set as the gate changes, before the window is made, which reads it once. */
  createComputed(
    on(welcome.gate, (now, before) => {
      if (before === "flow" && now === "window") {
        setLanding(welcome.isAgain() ? undefined : ALL);
      }
    }),
  );
  createEffect(
    on(welcome.gate, (now, before) => {
      if (before === "flow" && now === "window") {
        setHasFollowedFlow(true);
        if (!welcome.isEnding()) {
          toasts.show({ message: message("welcome-set-up-elsewhere") });
        }
      }
    }),
  );
  return { isAfterFlow: hasFollowedFlow, landing };
}

/** After the flow the window shows `landing`, chosen at once, so a view asked for during the flow, which the window is told of next, replaces it; and focus goes to its content, which a person who just finished setup has not been in yet. */
export function followLanding(sidebar: Pick<SidebarState, "select">, after: { landing: View | undefined; isAfterFlow: boolean }, content: () => HTMLElement | undefined): void {
  if (after.landing !== undefined) {
    sidebar.select(after.landing);
  }
  createEffect(() => after.isAfterFlow && content()?.focus());
}
