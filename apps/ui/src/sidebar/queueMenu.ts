import type { MenuItemSpec } from "../components";
import { message } from "../i18n";
import type { QueueView } from "../engine/rpc.gen";

export type QueueAction = "edit" | "pause" | "resume" | "delete";

const LABEL_IDS: Record<QueueAction, string> = { edit: "sidebar-queue-edit", pause: "sidebar-queue-pause", resume: "sidebar-queue-resume", delete: "sidebar-queue-delete" };

export function queueActions(queue: QueueView, isDimmed: boolean): QueueAction[][] {
  if (isDimmed) {
    return [];
  }
  const groups: QueueAction[][] = [["edit"], [queue.isPaused ? "resume" : "pause"]];
  return queue.isDefault ? groups : [...groups, ["delete"]];
}

export function queueMenuItems(groups: readonly QueueAction[][]): MenuItemSpec[][] {
  return groups.map((group) => group.map((id) => ({ id, label: message(LABEL_IDS[id]) })));
}

export interface DeleteQuestion {
  title: string;
  body: string;
  keep: string;
  confirm: string;
}

export function deleteQuestion(queue: QueueView, count: number, defaultName: string): DeleteQuestion {
  const target = message("sidebar-default-queue-name", { name: defaultName });
  const body = count === 0 ? message("sidebar-delete-body-empty") : count === 1 ? message("sidebar-delete-body-one", { target }) : message("sidebar-delete-body-many", { count, target });
  return { title: message("sidebar-delete-title", { name: queue.name }), body, keep: message("sidebar-keep"), confirm: message("sidebar-delete-confirm") };
}
