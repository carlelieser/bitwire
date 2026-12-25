// The steps of the welcome flow that are built (FEATURES F-5.1). The frame
// takes the list, so a step added here needs no change to it.

import { message } from "../i18n";
import { FolderStep } from "./FolderStep";
import { IntroStep } from "./IntroStep";
import type { WelcomeStepSpec } from "./step";

export const BUILT_STEPS: readonly WelcomeStepSpec[] = [
  { id: "welcome", title: () => message("welcome-intro-title"), name: () => message("welcome-intro-name"), Content: IntroStep, forwardLabel: () => message("welcome-get-started"), hasSkip: false },
  { id: "folder", title: () => message("welcome-folder-title"), name: () => message("welcome-folder-name"), Content: FolderStep, hasSkip: true },
];
