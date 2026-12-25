// The download limit setting: what the field shows, and what committing it
// sends. Every change applies at once (FEATURES §5 "Settings"): the switch and
// the unit when changed, the number on Enter or when left.

import { createEffect, createSignal, on } from "solid-js";

import type { Problem } from "../engine/errors";
import { checkRate, type RateDraft, rateDraftOf, rateSetting, settingRate } from "../limits/rateDraft";
import type { EngineSettingsStore } from "./engine";

export const DOWNLOAD = "limits.download";

export function createDownloadLimit(engine: EngineSettingsStore) {
  const stored = () => settingRate(engine.view()?.[DOWNLOAD]);
  const [typed, setTyped] = createSignal<RateDraft>();
  const [problem, setProblem] = createSignal<Problem>();
  createEffect(on(engine.resets, () => (setTyped(undefined), setProblem(undefined)), { defer: true }));
  /** Sends what the field says, once it is a valid limit that differs from the one in effect. */
  const commit = async (next: RateDraft) => {
    const checked = checkRate(next);
    if ("problem" in checked) {
      setTyped(next);
      return setProblem(checked.problem);
    }
    if (checked.value === stored()) {
      setTyped(undefined);
      return setProblem(undefined);
    }
    setTyped(next);
    const refusal = await engine.patch({ [DOWNLOAD]: checked.value === null ? null : rateSetting(checked.value) });
    setTyped(undefined);
    setProblem(refusal);
  };
  return { draft: () => typed() ?? rateDraftOf(stored()), problem, edit: setTyped, commit };
}
