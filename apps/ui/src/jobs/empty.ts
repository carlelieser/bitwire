// What a view with no jobs says and offers (FEATURES §5 "Empty states").

import type { View } from "../sidebar/views";

export type EmptyAction = "add" | "addToQueue" | "resumeAll";

export interface EmptyContent {
  message: string;
  actions: EmptyAction[];
  /** The first-run hint that a URL can be pasted anywhere. */
  hasPasteHint: boolean;
}

export interface EmptyFacts {
  hasPaused: boolean;
  /** A job was ever added; false on a first run. */
  hasHadJobs: boolean;
}

const STATE_MESSAGES = {
  downloading: "Nothing downloading",
  queued: "Queue is empty",
  waiting: "No downloads waiting to retry",
  paused: "No paused downloads",
  completed: "No completed downloads",
  failed: "No failed downloads",
} as const;

function only(message: string, actions: EmptyAction[] = []): EmptyContent {
  return { message, actions, hasPasteHint: false };
}

export function emptyContent(view: View, facts: EmptyFacts): EmptyContent {
  switch (view.kind) {
    case "all":
      return facts.hasHadJobs ? only("No downloads", ["add"]) : { message: "No downloads yet", actions: ["add"], hasPasteHint: true };
    case "queue":
      return only("No downloads in this queue", ["addToQueue"]);
    case "category":
      return only("No downloads in this category");
    case "state": {
      const canResume = view.state === "downloading" && facts.hasPaused;
      return only(STATE_MESSAGES[view.state], canResume ? ["resumeAll"] : []);
    }
  }
}

export function pasteHint(isMac: boolean): string {
  return `Or paste a URL anywhere with ${isMac ? "⌘V" : "Ctrl+V"}.`;
}

/** The new-download shortcut, shown on the button. */
export function addKey(isMac: boolean): string {
  return isMac ? "⌘N" : "Ctrl+N";
}

/** All waits for the history to tell a first run from a cleared one; other views need nothing more. */
export function isEmptyKnown(view: View, hasHadJobs: boolean | undefined): boolean {
  return view.kind !== "all" || hasHadJobs !== undefined;
}
