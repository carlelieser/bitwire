// The views the sidebar offers and which jobs each holds (FEATURES §5 "Sidebar").

import type { JobView } from "../engine/rpc.gen";
import { VIEW_LABELS, type ViewState, viewState } from "../jobs/format";

export type View = { kind: "all" } | { kind: "state"; state: ViewState } | { kind: "queue"; id: string };

export const ALL: View = { kind: "all" };

/** Top to bottom as the sidebar lists them. */
export const STATE_ORDER: readonly ViewState[] = ["downloading", "queued", "waiting", "paused", "completed", "failed"];

const STATE_PREFIX = "state:";
const QUEUE_PREFIX = "queue:";

/** The view as stored, and as the per-view column layout is keyed. */
export function viewKey(view: View): string {
  switch (view.kind) {
    case "all":
      return "all";
    case "state":
      return STATE_PREFIX + view.state;
    case "queue":
      return QUEUE_PREFIX + view.id;
  }
}

/** `undefined` when the text names no view. */
export function parseViewKey(key: string | null): View | undefined {
  if (key === "all") {
    return ALL;
  }
  const state = STATE_ORDER.find((candidate) => key === STATE_PREFIX + candidate);
  if (state !== undefined) {
    return { kind: "state", state };
  }
  return key?.startsWith(QUEUE_PREFIX) === true && key.length > QUEUE_PREFIX.length ? { kind: "queue", id: key.slice(QUEUE_PREFIX.length) } : undefined;
}

export function isInView(view: View, job: JobView): boolean {
  switch (view.kind) {
    case "all":
      return true;
    case "state":
      return viewState(job.state) === view.state;
    case "queue":
      return job.queue === view.id;
  }
}

/** A stored queue view whose queue is gone falls back to All; `null` queues means the list has not loaded yet. */
export function resolveView(view: View, queueIds: readonly string[] | null): View {
  const isGone = view.kind === "queue" && queueIds !== null && !queueIds.includes(view.id);
  return isGone ? ALL : view;
}

/** The name the sidebar item and the list title show. */
export function viewName(view: View, queueNames: ReadonlyMap<string, string>): string {
  switch (view.kind) {
    case "all":
      return "All";
    case "state":
      return VIEW_LABELS[view.state];
    case "queue":
      return queueNames.get(view.id) ?? "Queue";
  }
}
