// What the welcome flow's frame knows of a step.

import type { Accessor, Component } from "solid-js";

import type { EngineSettingsStore, SettingsKey } from "../settings/engine";
import type { Shell } from "../shell";
import type { Refusal } from "./stepWrite";

export interface StepProps {
  /** The settings the step's controls read and write; what they write waits for Continue. */
  settings: EngineSettingsStore;
  shell: Shell;
  /** A control says its text fails its check (`undefined`: it passes), and Continue waits while any does. */
  reportProblem: (control: string, problem: string | undefined) => void;
  /** Drops what the step holds for a setting, so its control shows the value in effect again. */
  unstage: (key: SettingsKey) => void;
  /** The engine refused what the step holds for a field, and the field shows why; Continue waits until the field is edited. */
  fieldRefusal: Accessor<Refusal | undefined>;
  /** The person edited the field, so the refusal no longer holds. */
  clearFieldRefusal: () => void;
}

export interface WelcomeStepSpec {
  id: string;
  /** Read when the step draws, since the window's language is set just before the first render. */
  title: () => string;
  /** The step's name, as a sentence about its choices gives it. */
  name: () => string;
  Content: Component<StepProps>;
  /** The word on the forward button where it is not **Continue**; **Done** replaces it on the last step. */
  forwardLabel?: () => string;
  /** Whether the step has a **Skip**; the first step has **Skip setup** beside its forward button instead. */
  hasSkip: boolean;
}
