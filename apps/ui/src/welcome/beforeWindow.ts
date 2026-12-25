import { type Accessor, createComputed, createEffect, createSignal, on, onCleanup } from "solid-js";

import { toasts } from "../components";
import { message } from "../i18n";
import type { SidebarState } from "../sidebar/state";
import { ALL, type View } from "../sidebar/views";
import type { Shell } from "../shell";
import type { WelcomeGate, WelcomeGateStore } from "./gate";


/** Keeps the latest value `source` gives before the main window shows and replays it to the first listener. */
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

export function replayEarlyRequests(shell: Shell, gate: Accessor<WelcomeGate>): Shell {
  return {
    ...shell,
    onAddDownload: replaying<void>(gate, shell.onAddDownload),
    onShowView: replaying<string>(gate, shell.onShowView),
    onShowJob: replaying<string>(gate, shell.onShowJob),
  };
}

/** Tray and menu requests wait while the flow shows (#401); a reloaded page tells the shell again. */
export function reportSetupState(shell: Pick<Shell, "setupState">, gate: Accessor<WelcomeGate>): void {
  createEffect(() => {
    if (gate() === "flow") {
      shell.setupState(true);
      onCleanup(() => shell.setupState(false));
    }
  });
}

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

/** A first run lands on All; a re-run names no view, so the person stays where they were. */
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

/** `landing` is chosen at once so a view requested during the flow, replayed next, replaces it. */
export function followLanding(sidebar: Pick<SidebarState, "select">, after: { landing: View | undefined; isAfterFlow: boolean }, content: () => HTMLElement | undefined): void {
  if (after.landing !== undefined) {
    sidebar.select(after.landing);
  }
  createEffect(() => after.isAfterFlow && content()?.focus());
}
