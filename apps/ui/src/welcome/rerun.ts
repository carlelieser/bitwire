// The welcome flow run again from Settings (FEATURES F-5.1): whether it is
// open, and a request for it that waits until the window knows what to show.

import { type Accessor, createEffect, createSignal, untrack } from "solid-js";

import type { Connection } from "../engine/connection";
import type { WelcomeGate } from "./gate";

/** `never`: not run again; `open`: the flow is open for a re-run; `ended`: it was, and is closed. */
type Phase = "never" | "open" | "ended";

export function createRerun(connection: Accessor<Connection>) {
  const [phase, setPhase] = createSignal<Phase>("never");
  const [isHeld, setIsHeld] = createSignal(false);
  const isFailed = () => connection().kind === "failed";
  createEffect(() => {
    if (isFailed()) {
      setIsHeld(false);
      setPhase((now) => (now === "open" ? "ended" : now));
    }
  });
  return {
    isOpen: () => phase() === "open",
    isAgain: () => phase() !== "never",
    /** The re-run is over, however it ended. */
    end: () => setPhase((now) => (now === "open" ? "ended" : now)),
    /** Settings asked: it opens when the main window shows, waits while that is not known, and does nothing while the flow is open; it is refused while Start failed shows, which the answer says. */
    request: (gate: WelcomeGate): "refused" | "taken" => {
      if (isFailed()) {
        return "refused";
      }
      if (gate === "window") {
        setPhase("open");
      } else if (gate === "unread") {
        setIsHeld(true);
      }
      return "taken";
    },
    /** Called as the gate and the settings view change: a held request runs once the settings view was read and no first run is due, and is dropped otherwise. */
    settle: (gate: WelcomeGate, hasView: boolean) => {
      if (isHeld() && gate !== "unread") {
        setIsHeld(false);
        untrack(() => gate === "window" && hasView && !isFailed() && setPhase("open"));
      }
    },
  };
}

export type Rerun = ReturnType<typeof createRerun>;
