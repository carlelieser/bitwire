// A queue's context menu (FEATURES §5 "Sidebar"): Edit…, Pause or Resume,
// and Delete… for any queue but the default one.

import type { MenuItemSpec } from "../components";
import type { QueueView } from "../engine/rpc.gen";

export type QueueAction = "edit" | "pause" | "resume" | "delete";

const LABELS: Record<QueueAction, string> = { edit: "Edit…", pause: "Pause", resume: "Resume", delete: "Delete…" };

/** The actions that apply, in groups; none while the engine is away. */
export function queueActions(queue: QueueView, isDimmed: boolean): QueueAction[][] {
  if (isDimmed) {
    return [];
  }
  const groups: QueueAction[][] = [["edit"], [queue.isPaused ? "resume" : "pause"]];
  return queue.isDefault ? groups : [...groups, ["delete"]];
}

export function queueMenuItems(groups: readonly QueueAction[][]): MenuItemSpec[][] {
  return groups.map((group) => group.map((id) => ({ id, label: LABELS[id] })));
}

export interface DeleteQuestion {
  title: string;
  body: string;
  keep: string;
  confirm: string;
}

/** The delete confirmation (FEATURES §5.1 "Confirmation dialogs"); `count` is the queue's jobs. */
export function deleteQuestion(queue: QueueView, count: number, defaultName: string): DeleteQuestion {
  const target = `the ${defaultName} queue`;
  const body = count === 0 ? "It has no downloads." : count === 1 ? `Its 1 download moves to ${target}.` : `Its ${count} downloads move to ${target}.`;
  return { title: `Delete the queue ${queue.name}?`, body, keep: "Keep", confirm: "Delete queue" };
}
