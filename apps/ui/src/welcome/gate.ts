// Whether the main window shows the welcome flow (FEATURES F-5.1): decided
// from `welcome.version`, which the engine keeps per data folder (A-71).

import { type Accessor, createMemo } from "solid-js";

import type { Connection } from "../engine/connection";
import type { EngineSettingsStore } from "../settings/engine";

/** The version of the flow in this build; a data folder below it is shown the flow. */
export const WELCOME_VERSION = 1;

/** `unread`: the value is not known yet; `flow`: the flow shows; `window`: the main window shows. */
export type WelcomeGate = "unread" | "flow" | "window";

export interface GateFacts {
  /** `undefined` until the engine has answered. */
  version: number | undefined;
  hasReadFailed: boolean;
  /** The engine is away, so no answer is coming. */
  isStopped: boolean;
}

export function gateFor(facts: GateFacts): WelcomeGate {
  if (facts.version !== undefined) {
    return facts.version < WELCOME_VERSION ? "flow" : "window";
  }
  return facts.hasReadFailed || facts.isStopped ? "window" : "unread";
}

/** Once the main window shows, it stays: a later read or a reset of the mark never swaps it for the flow. */
export function createWelcomeGate(settings: EngineSettingsStore, connection: Accessor<Connection>): Accessor<WelcomeGate> {
  return createMemo<WelcomeGate>(
    (previous) =>
      previous === "window"
        ? previous
        : gateFor({ version: settings.view()?.["welcome.version"], hasReadFailed: settings.failure() !== undefined, isStopped: connection().kind === "stopped" }),
    "unread",
  );
}
