// What the welcome flow's frame knows of a step.

import type { Component } from "solid-js";

import type { EngineSettingsStore } from "../settings/engine";
import type { Shell } from "../shell";

export interface StepProps {
  /** The settings the step's controls read and write; what they write waits for Continue. */
  settings: EngineSettingsStore;
  shell: Shell;
}

export interface WelcomeStepSpec {
  id: string;
  title: string;
  Content: Component<StepProps>;
  /** The word on the forward button where it is not **Continue**; **Done** replaces it on the last step. */
  forwardLabel?: string;
  /** Whether the step has a **Skip**; the first step has **Skip setup** beside its forward button instead. */
  hasSkip: boolean;
}
