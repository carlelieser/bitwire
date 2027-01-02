import type { View } from "../sidebar/views";
import { message } from "../i18n";

export type EmptyAction = "add" | "addToQueue" | "resumeAll";

export interface EmptyContent {
  message: string;
  actions: EmptyAction[];
  /** The first-run hint that a URL can be pasted anywhere. */
  hasPasteHint: boolean;
  /** A note shown under the message, when the view has one. */
  retentionNote: string | undefined;
}

export interface EmptyFacts {
  hasPaused: boolean;
  /** A job was ever added; false on a first run. */
  hasHadJobs: boolean;
  /** The `history.retention` value, when it is known. */
  retention: string | undefined;
}

const STATE_MESSAGE_IDS = {
  downloading: "jobs-view-empty-downloading",
  queued: "jobs-view-empty-queued",
  waiting: "jobs-view-empty-waiting",
  paused: "jobs-view-empty-paused",
  completed: "jobs-view-empty-completed",
  failed: "jobs-view-empty-failed",
} as const;

function only(message: string, actions: EmptyAction[] = []): EmptyContent {
  return { message, actions, hasPasteHint: false, retentionNote: undefined };
}

function retentionNote(retention: string | undefined): string | undefined {
  const days = /^(\d+)d$/.exec(retention ?? "")?.[1];
  if (days !== undefined) {
    return message("jobs-view-empty-completed-retention-days", { count: Number(days) });
  }
  const items = /^(\d+) items?$/.exec(retention ?? "")?.[1];
  return items === undefined ? undefined : message("jobs-view-empty-completed-retention-items", { count: Number(items) });
}

export function emptyContent(view: View, facts: EmptyFacts): EmptyContent {
  switch (view.kind) {
    case "all":
      return facts.hasHadJobs ? only(message("jobs-view-empty-none"), ["add"]) : { message: message("jobs-view-empty-none-yet"), actions: ["add"], hasPasteHint: true, retentionNote: undefined };
    case "queue":
      return only(message("jobs-view-empty-queue"), ["addToQueue"]);
    case "category":
      return only(message("jobs-view-empty-category"));
    case "state": {
      const canResume = view.state === "downloading" && facts.hasPaused;
      const content = only(message(STATE_MESSAGE_IDS[view.state]), canResume ? ["resumeAll"] : []);
      return view.state === "completed" ? { ...content, retentionNote: retentionNote(facts.retention) } : content;
    }
  }
}

export function pasteHint(isMac: boolean): string {
  return message("jobs-paste-hint", { key: isMac ? "⌘V" : "Ctrl+V" });
}

export function addKey(isMac: boolean): string {
  return message(isMac ? "jobs-empty-add-key" : "jobs-empty-add-key-alt");
}

/** All waits for the history to tell a first run from a cleared one; other views need nothing more. */
export function isEmptyKnown(view: View, hasHadJobs: boolean | undefined): boolean {
  return view.kind !== "all" || hasHadJobs !== undefined;
}
