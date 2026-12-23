// One check of the jobs events touched (FEATURES §5 "Reading the list"):
// which still match the list's query, and where each now goes among the
// rows read, applied as moves to the order as it is when the answers are
// in, so pages, removals, and events that landed meanwhile all hold.

import type { EngineApi } from "../engine/rpc.gen";
import type { ListParams } from "./listQuery";
import { noPlacement, placeTouched, type Placement } from "./listPlace";
import { readNextId, readOrder, readTotal } from "./listRead";
import type { ListWindow } from "./listWindow";

/** What a check found: the moves it made, and the jobs to check again, whose places the order moved from under it. */
export interface CheckResult {
  again: string[];
  /** The first row in view that no event moved, and how far below the top it is, for the view to keep. */
  anchor: { id: string; offset: number } | null;
}

export type Anchor = CheckResult["anchor"];

/** The ids of the order read without the touched jobs, so their places are found among the rest; a selected job waiting for its page is out of the order read, and says nothing of where another goes. */
function baseOf(window: ListWindow, touched: ReadonlySet<string>): string[] {
  return window.ids().filter((id) => !touched.has(id) && !window.rows.isAwaiting(id));
}

/** Under a live sort rows do not move: a job that came to match goes first, unless it sorts past the rows read, which its page brings. */
async function livePlacement(api: EngineApi, params: ListParams, window: ListWindow, touched: readonly string[]): Promise<Placement> {
  const set = new Set(touched);
  const edge = window.rows.edge.filter((id) => !set.has(id)).slice(-1);
  const answer = touched.length === 0 ? [] : await readOrder(api, params, [...touched, ...edge]);
  const last = edge[0] === undefined ? -1 : answer.indexOf(edge[0]);
  const isPast = (at: number) => last >= 0 && at > last && !window.isComplete;
  const placement = noPlacement();
  answer.filter((id) => set.has(id)).forEach((id) => placement.matched.add(id));
  answer.forEach((id, at) => {
    if (!set.has(id) || window.rows.isRead(id)) {
      return;
    }
    return isPast(at) ? placement.pastRead.push(id) : placement.after.set(id, null);
  });
  return placement;
}

/**
 * Jobs past the rows read while the last id read was touched, which may sort
 * before where the next page begins, as that page starts after the key the
 * last id had when it was read: the first id of that page tells. Those
 * before it, or all when no page is left, go last now and wait for no page,
 * as none brings them; those at or after it are left to the pages that
 * bring them; one that no longer matches is checked again.
 */
async function settleAwaited(api: EngineApi, params: ListParams, cursor: string | undefined, placement: Placement): Promise<void> {
  const awaited = placement.awaited;
  if (awaited.length === 0 || cursor === undefined) {
    return;
  }
  placement.awaited = [];
  const next = await readNextId(api, params, cursor);
  if (next === undefined) {
    return;
  }
  const answer = await readOrder(api, params, [...new Set([...awaited, next])]);
  const at = answer.indexOf(next);
  const isPast = (id: string) => at < 0 || id === next || answer.indexOf(id) > at;
  const past = awaited.filter(isPast);
  past.forEach((id) => placement.after.delete(id));
  past.forEach((id) => (at >= 0 && answer.includes(id) ? placement.pastRead.push(id) : placement.again.push(id)));
}

/** What a check asks: the jobs events touched, under the list's params, and the ids events touched since, whose places no longer hold. */
export interface CheckAsk {
  params: ListParams;
  touched: readonly string[];
  unsure: () => Iterable<string>;
}

export async function checkTouched(api: EngineApi, window: ListWindow, ask: CheckAsk): Promise<{ placement: Placement; total: number }> {
  const { params, touched } = ask;
  const read = (ids: readonly string[]) => readOrder(api, params, ids);
  const isLive = window.sort !== null;
  const base = { ids: baseOf(window, new Set(touched)), isComplete: window.isComplete, last: window.rows.edge[window.rows.edge.length - 1], unsure: ask.unsure };
  const placement = touched.length === 0 ? noPlacement() : isLive ? await livePlacement(api, params, window, touched) : await placeTouched(read, touched, base);
  await settleAwaited(api, params, window.nextCursor, placement);
  const total = await readTotal(api, params);
  return { placement, total };
}

/** The first row in view that no event touched, so the view keeps it where it is on screen. */
export function anchorOf(window: ListWindow, touched: ReadonlySet<string>): CheckResult["anchor"] {
  const { first, last } = window.view;
  const order = window.ids();
  const index = order.slice(first, last + 1).findIndex((id) => !touched.has(id));
  return index < 0 ? null : { id: order[first + index] as string, offset: index };
}

interface Applied {
  /** The jobs removed while the check waited: they are gone and are not put back. */
  removed: ReadonlySet<string>;
  /** Whether a page of ids came while the check waited, which may hold the jobs it found past the rows read. */
  hasGrown: boolean;
}

/** Applies the placement to the order as it is now; returns the touched jobs whose places no longer hold, to be checked again. */
export function applyCheck(window: ListWindow, touched: readonly string[], found: { placement: Placement; total: number }, since: Applied): string[] {
  const { placement } = found;
  const rows = window.rows;
  const again = placement.again.filter((id) => !since.removed.has(id));
  const after = new Map<string, string | null>();
  placement.after.forEach((anchor, id) => {
    if (since.removed.has(id)) {
      return;
    }
    return anchor === null || rows.isRead(anchor) ? after.set(id, anchor) : again.push(id);
  });
  const past = placement.pastRead.filter((id) => !since.removed.has(id));
  touched.forEach((id) => rows.unawait(id));
  const awaited = placement.awaited.filter((id) => after.has(id));
  if (since.hasGrown) {
    again.push(...past, ...awaited);
    awaited.forEach((id) => after.delete(id));
  } else {
    awaited.forEach((id) => rows.awaitPage(id));
  }
  const stays = (id: string) => rows.isPinned(id) && rows.isRead(id);
  const gone = touched.filter((id) => !placement.matched.has(id) && !since.removed.has(id));
  const pastKept = since.hasGrown ? [] : past.filter(stays);
  pastKept.forEach((id) => rows.awaitPage(id));
  const leaving = [...gone, ...(since.hasGrown ? [] : past)].filter((id) => !stays(id));
  const out = new Set([...after.keys(), ...leaving]);
  rows.apply({ out, after, kept: gone.filter(stays), matched: [...placement.matched] }, found.total);
  return again;
}
