// The engine keeps at most 8, slowest first, each once, and has the last word
// (ARCHITECTURE §12.4); the list shown is what it answers with.

import { createEffect, createSignal, on } from "solid-js";

import type { Problem } from "../engine/errors";
import { parseRate } from "../limits/rate";
import { rateProblem, rateSetting } from "../limits/rateDraft";
import type { EngineSettingsStore } from "./engine";
import type { Checked } from "./values";

export const PRESETS = "limits.presets";

export function presetEntry(text: string): Checked<string> {
  const bytes = parseRate(text);
  const problem = rateProblem(bytes, "limits.presets");
  return problem === undefined && typeof bytes === "number" ? { value: rateSetting(bytes) } : { problem: problem ?? "" };
}

export function withPreset(presets: readonly string[], preset: string): string[] {
  return [...presets, preset];
}

export function withoutPreset(presets: readonly string[], index: number): string[] {
  return presets.filter((_, position) => position !== index);
}

export function createPresetEditor(engine: EngineSettingsStore) {
  const [text, setText] = createSignal("");
  const [problem, setProblem] = createSignal<Problem>();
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
