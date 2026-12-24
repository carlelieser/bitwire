// Where the welcome flow is, and what Continue, Done, Skip, Back and Skip
// setup do (P-75): a step's choices apply when it is left forward by Continue
// or Done; the mark that the flow is finished is written when it ends.

import { createSignal } from "solid-js";

import type { SettingsPatchParams } from "../engine/rpc.gen";
import type { EngineSettingsStore } from "../settings/engine";
import { WELCOME_VERSION } from "./gate";
import { createStagedSettings } from "./staged";

export interface WelcomeOptions {
  stepCount: () => number;
  engine: EngineSettingsStore;
  /** Called after the mark is written, by whichever way the flow ends. */
  onFinish: () => void;
}

const MARK: SettingsPatchParams = { "welcome.version": WELCOME_VERSION };

export function createWelcome(options: WelcomeOptions) {
  const staged = createStagedSettings(options.engine);
  const [index, setIndex] = createSignal(0);
  const [error, setError] = createSignal<string>();
  const [isBusy, setIsBusy] = createSignal(false);
  const isFirst = () => index() === 0;
  const isLast = () => index() >= options.stepCount() - 1;
  const moveTo = (position: number) => {
    staged.discard();
    setError(undefined);
    setIndex(position);
  };
  /** One write, so a refusal leaves nothing half applied; the engine's reason stays on the step. */
  const write = async (changes: SettingsPatchParams): Promise<boolean> => {
    if (Object.keys(changes).length === 0) {
      return true;
    }
    setIsBusy(true);
    const reason = await options.engine.patch(changes);
    setIsBusy(false);
    setError(reason);
    return reason === undefined;
  };
  const leave = async (changes: SettingsPatchParams) => {
    if (isBusy()) {
      return;
    }
    const isEnding = isLast();
    if (!(await write(isEnding ? { ...changes, ...MARK } : changes))) {
      return;
    }
    if (isEnding) {
      staged.discard();
      options.onFinish();
    } else {
      moveTo(index() + 1);
    }
  };
  const skipSetup = async () => {
    if (!isBusy() && (await write(MARK))) {
      staged.discard();
      options.onFinish();
    }
  };
  return {
    index,
    isFirst,
    isLast,
    isBusy,
    error,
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
