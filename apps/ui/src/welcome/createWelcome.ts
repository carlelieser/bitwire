// Where the welcome flow is, and what Continue, Done, Skip, Back and Skip
// setup do (P-75): a step's choices apply when it is left forward by Continue
// or Done; the mark that the flow is finished is written when it ends.

import { createSignal } from "solid-js";

import type { SettingsPatchParams } from "../engine/rpc.gen";
import type { EngineSettingsStore } from "../settings/engine";
import { WELCOME_VERSION } from "./gate";
import { createStagedSettings } from "./staged";
import { createStepWrite } from "./stepWrite";

export interface WelcomeOptions {
  stepCount: () => number;
  engine: EngineSettingsStore;
  /** Called after the mark is written, by whichever way the flow ends. */
  onFinish: () => void;
}

const MARK: SettingsPatchParams = { "welcome.version": WELCOME_VERSION };

export function createWelcome(options: WelcomeOptions) {
  const staged = createStagedSettings(options.engine);
  const step = createStepWrite(options.engine);
  const [index, setIndex] = createSignal(0);
  const isLast = () => index() >= options.stepCount() - 1;
  const moveTo = (position: number) => {
    staged.discard();
    step.clearError();
    setIndex(position);
  };
  const finish = () => {
    staged.discard();
    options.onFinish();
  };
  const leave = async (changes: SettingsPatchParams) => {
    if (step.isBusy()) {
      return;
    }
    const isEnding = isLast();
    if (!(await step.write(isEnding ? { ...changes, ...MARK } : changes))) {
      return;
    }
    return isEnding ? finish() : moveTo(index() + 1);
  };
  const skipSetup = async () => {
    if (!step.isBusy() && (await step.write(MARK))) {
      finish();
    }
  };
  return {
    index,
    isFirst: () => index() === 0,
    isLast,
    isBusy: step.isBusy,
    error: step.error,
    /** The settings the step's controls read and write. */
    settings: staged.store,
    /** **Continue**, or **Done** on the last step: applies the step's choices. */
    next: () => leave(staged.pending()),
    /** **Skip**: the step's settings stay as they were when it opened. */
    skip: () => leave({}),
    /** **Back**: returns without applying the step's choices. */
    back: () => moveTo(index() - 1),
    skipSetup,
  };
}

export type Welcome = ReturnType<typeof createWelcome>;
