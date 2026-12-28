// The views the sidebar offers and which jobs each holds (FEATURES §5 "Sidebar").

import type { JobView } from "../engine/rpc.gen";
import { type ViewState, viewLabel, viewState } from "../jobs/format";
import { message } from "../i18n";

export type View = { kind: "all" } | { kind: "state"; state: ViewState } | { kind: "queue"; id: string } | { kind: "category"; id: string };

export const ALL: View = { kind: "all" };

export const STATE_ORDER: readonly ViewState[] = ["downloading", "queued", "waiting", "paused", "completed", "failed"];

const STATE_PREFIX = "state:";
const QUEUE_PREFIX = "queue:";
const CATEGORY_PREFIX = "category:";

export function viewKey(view: View): string {
  switch (view.kind) {
    case "all":
      return "all";
    case "state":
      return STATE_PREFIX + view.state;
    case "queue":
      return QUEUE_PREFIX + view.id;
    case "category":
      return CATEGORY_PREFIX + view.id;
  }
}

export function parseViewKey(key: string | null): View | undefined {
  if (key === "all") {
    return ALL;
  }
  const state = STATE_ORDER.find((candidate) => key === STATE_PREFIX + candidate);
  if (state !== undefined) {
    return { kind: "state", state };
  }
  return idAfter(key, QUEUE_PREFIX, "queue") ?? idAfter(key, CATEGORY_PREFIX, "category");
}

function idAfter(key: string | null, prefix: string, kind: "queue" | "category"): View | undefined {
  return key?.startsWith(prefix) === true && key.length > prefix.length ? { kind, id: key.slice(prefix.length) } : undefined;
}

export function isInView(view: View, job: JobView): boolean {
  switch (view.kind) {
    case "all":
      return true;
    case "state":
      return viewState(job.state) === view.state;
    case "queue":
      return job.queue === view.id;
    case "category":
      return job.category === view.id;
  }
}

export interface KnownIds {
  queues: readonly string[] | null;
  categories: readonly string[] | null;
}

function knownFor(view: View, known: KnownIds): readonly string[] | null {
  switch (view.kind) {
    case "queue":
      return known.queues;
    case "category":
      return known.categories;
    default:
      return null;
  }
}

/** A stored queue or category view whose queue or category is gone falls back to All. */
export function resolveView(view: View, known: KnownIds): View {
  const ids = knownFor(view, known);
  const isGone = ids !== null && "id" in view && !ids.includes(view.id);
  return isGone ? ALL : view;
}

export function viewName(view: View, names: { queues: ReadonlyMap<string, string>; categories: ReadonlyMap<string, string> }): string {
  switch (view.kind) {
    case "all":
      return message("sidebar-all");
    case "state":
      return viewLabel(view.state);
    case "queue":
      return names.queues.get(view.id) ?? message("sidebar-queue-not-found");
    case "category":
      return names.categories.get(view.id) ?? message("sidebar-category-not-found");
  }
}
