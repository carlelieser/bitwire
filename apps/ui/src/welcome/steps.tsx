// The steps of the welcome flow that are built (FEATURES F-5.1). The frame
// takes the list, so a step added here needs no change to it.

import { FolderStep } from "./FolderStep";
import { IntroStep } from "./IntroStep";
import type { WelcomeStepSpec } from "./step";

export const BUILT_STEPS: readonly WelcomeStepSpec[] = [
  { id: "welcome", title: "Welcome to Bitwire", Content: IntroStep, forwardLabel: "Get started", hasSkip: false },
  { id: "folder", title: "Where should downloads go?", Content: FolderStep, hasSkip: true },
];
