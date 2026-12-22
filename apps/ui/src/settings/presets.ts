// What the speed limit presets list accepts before it is sent. The engine
// keeps at most 8, slowest first, each once, and has the last word
// (ARCHITECTURE §12.4); the list shown is what it answers with.

import { createEffect, createSignal, on } from "solid-js";

import { parseRate } from "../limits/rate";
import { RATE_RANGE, rateSetting } from "../limits/rateDraft";
import type { EngineSettingsStore } from "./engine";
import type { Checked } from "./values";

export const PRESETS = "limits.presets";

const PRESET_PROBLEM = "Enter a speed from 1 KB/s to 100 GB/s, such as 5 or 500k.";

/** The preset text to send for what was typed, or why it is not a limit. */
export function presetEntry(text: string): Checked<string> {
  const bytes = parseRate(text);
  const isInRange = typeof bytes === "number" && bytes >= RATE_RANGE.min && bytes <= RATE_RANGE.max;
  return isInRange ? { value: rateSetting(bytes) } : { problem: PRESET_PROBLEM };
}

/** The list to send after adding `preset`; the engine sorts it and drops a repeat. */
export function withPreset(presets: readonly string[], preset: string): string[] {
  return [...presets, preset];
}

/** The list to send without the entry at `index`. */
export function withoutPreset(presets: readonly string[], index: number): string[] {
  return presets.filter((_, position) => position !== index);
}

/** The list in effect, what is typed to add, and why the last change was refused. */
export function createPresetEditor(engine: EngineSettingsStore) {
  const [text, setText] = createSignal("");
  const [problem, setProblem] = createSignal<string>();
  const presets = () => engine.view()?.[PRESETS] ?? [];
  createEffect(on(engine.resets, () => (setText(""), setProblem(undefined)), { defer: true }));
  const save = async (next: string[]) => {
    const refusal = await engine.patch({ [PRESETS]: next });
    setProblem(refusal);
    return refusal === undefined;
  };
  return {
    presets,
    text,
    problem,
    setText: (typed: string) => (setText(typed), setProblem(undefined)),
    isEditable: () => engine.isEditable(PRESETS),
    add: async () => {
      const checked = presetEntry(text());
      if ("problem" in checked) {
        return setProblem(checked.problem);
      }
      if (await save(withPreset(presets(), checked.value))) {
        setText("");
      }
    },
    remove: (index: number) => save(withoutPreset(presets(), index)),
  };
}

export type PresetEditor = ReturnType<typeof createPresetEditor>;
