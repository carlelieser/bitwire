// Whether the main window shows the welcome flow (FEATURES F-5.1): decided
// from `welcome.version`, which the engine keeps per data folder (A-71).

import { type Accessor, createEffect, createMemo, createSignal, untrack } from "solid-js";

import type { Connection } from "../engine/connection";
import type { EngineSettingsStore } from "../settings/engine";

/** The version of the flow in this build; a data folder below it is shown the flow. */
export const WELCOME_VERSION = 1;

/** `unread`: the value is not known yet; `flow`: the flow shows; `window`: the main window shows. */
export type WelcomeGate = "unread" | "flow" | "window";

export const MISSING_MARK_WARNING = "settings view has no welcome.version; treated as set up";

export interface GateFacts {
  /** The engine has answered with its settings. */
  hasView: boolean;
  /** `undefined` when the answer has no `welcome.version`. */
  version: number | undefined;
  hasReadFailed: boolean;
  /** The engine is away, so no answer is coming. */
  isStopped: boolean;
}

export function gateFor(facts: GateFacts): WelcomeGate {
  if (facts.hasView) {
    return facts.version !== undefined && facts.version < WELCOME_VERSION ? "flow" : "window";
  }
  return facts.hasReadFailed || facts.isStopped ? "window" : "unread";
}

/**
 * The gate once the window is up: once the main window shows it stays, a
 * later read or a reset of the mark never swaps it for the flow. A mark the
 * settings report as fixed is final: the flow never writes it (FEATURES F-5.1).
 */
export function createWelcomeGate(settings: EngineSettingsStore, connection: Accessor<Connection>) {
  const [isLeft, setIsLeft] = createSignal(false);
  const [again, setAgain] = createSignal<"never" | "open" | "ended">("never");
  const [isHeld, setIsHeld] = createSignal(false);
  const [isEnding, setIsEnding] = createSignal(false);
  const decide = (): WelcomeGate => {
    const view = settings.view();
    const facts = { hasView: view !== undefined, version: view?.["welcome.version"], hasReadFailed: settings.failure() !== undefined, isStopped: connection().kind === "stopped" };
    if (facts.hasView && facts.version === undefined) {
      console.warn(MISSING_MARK_WARNING);
    }
    return gateFor(facts);
  };
  const gate = createMemo<WelcomeGate>((previous) => (again() === "open" ? "flow" : previous === "window" || isLeft() ? "window" : decide()), "unread");
  createEffect(() => {
    if (isHeld() && gate() !== "unread") {
      setIsHeld(false);
      untrack(() => gate() === "window" && setAgain("open"));
    }
  });
  return {
    gate,
    /** Whether the mark is never written: a variable, a flag or the policy fixes it, or the flow is run again, which finds it at the current version already. */
    isMarkFixed: () => again() === "open" || settings.fixedBy("welcome.version") !== undefined,
    /** Whether the flow is, or was last, run again from Settings, so it started from the person's values and ends where they were. */
    isAgain: () => again() !== "never",
    /** Settings asked for the flow again. It is held while the answer to whether a first run is due is on its way, and runs once it is read, unless a first run is due; it does nothing while a flow is open or Start failed shows. */
    runAgain: () => {
      if (connection().kind === "failed") {
        return;
      }
      if (gate() === "window") {
        setAgain("open");
      } else if (gate() === "unread") {
        setIsHeld(true);
      }
    },
    /** Whether the flow itself is ending, so its closing is not another client's doing. */
    isEnding,
    setEnding: setIsEnding,
    /** Shows the main window now, writing nothing; the flow shows again at the next start unless the mark was written. */
    leave: () => (setIsEnding(true), setIsLeft(true), setAgain((phase) => (phase === "open" ? "ended" : phase))),
  };
}

export type WelcomeGateStore = ReturnType<typeof createWelcomeGate>;
