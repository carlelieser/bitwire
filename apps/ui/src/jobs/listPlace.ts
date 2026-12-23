// Where changed jobs go in the order the window has read, found from the
// engine's own order of a few named jobs (`job.list` `ids`), so the window
// holds no sort rule of its own (FEATURES §5 "Sorting and order"). A job is
// placed after a neighbour by id, not at an index, so the place still holds
// once pages or other events have moved the order on.

import { PAGE } from "./listRead";

/** At most `count` ids of `base`, spread evenly, its first and last among them. */
export function samplesOf(base: readonly string[], count: number): string[] {
  if (base.length <= count) {
    return [...base];
  }
  const step = (base.length - 1) / (count - 1);
  return Array.from({ length: count }, (_, index) => base[Math.round(index * step)] as string);
}

/** A changed job's place between two ids of the base: the index of the one before it (-1 for none) and of the one after (the length for none). */
export interface Bounds {
  after: number;
  before: number;
}

/** For each changed job in `answer`, the nearest ids of the base around it in the engine's order; `index` gives each base id's place, `size` the base's length. */
export function boundsIn(index: ReadonlyMap<string, number>, size: number, answer: readonly string[], changed: ReadonlySet<string>): Map<string, Bounds> {
  const found = new Map<string, Bounds>();
  let after = -1;
  const waiting: string[] = [];
  for (const id of answer) {
    const at = index.get(id);
    if (changed.has(id)) {
      waiting.push(id);
    } else if (at !== undefined) {
      waiting.splice(0).forEach((each) => found.set(each, { after, before: at }));
      after = at;
    }
  }
  waiting.forEach((each) => found.set(each, { after, before: size }));
  return found;
}

/** What the engine's order says of the touched jobs. */
export interface Placement {
  /** Each touched job that matches, with the id of the base it now follows; `null` for the first place. */
  after: Map<string, string | null>;
  /** Touched jobs that match and sort after every row read while more are to come: a later page brings them. */
  pastRead: string[];
  /** Touched jobs that sort after every row of the base while more are to come, the last id read being touched or gone, so they may come before where the next page begins: they go last and wait for a page that may bring them. */
  awaited: string[];
  /** Touched jobs that matched the first read and not a later one: they changed again, and are checked again. */
  again: string[];
  /** Touched jobs the first read found matching; the others no longer match. */
  matched: Set<string>;
}

export function noPlacement(): Placement {
  return { after: new Map(), pastRead: [], awaited: [], again: [], matched: new Set() };
}

/** Which of the named jobs match, in the engine's order; at most PAGE ids. */
export type ReadOrder = (ids: readonly string[]) => Promise<string[]>;

interface Group {
  jobs: string[];
  bounds: Bounds;
}

/** The ids a group's next read names: its jobs and the base between its bounds, sampled when they would not fit one read. */
function namedOf(base: readonly string[], group: Group): string[] {
  const between = base.slice(group.bounds.after + 1, group.bounds.before);
  const isExact = group.jobs.length + between.length <= PAGE;
  return [...group.jobs, ...(isExact ? between : samplesOf(between, PAGE - group.jobs.length))];
}

/** Groups packed into reads of at most PAGE ids, as lists of their indexes. */
function packed(named: readonly string[][]): number[][] {
  const reads: number[][] = [];
  let size = PAGE;
  named.forEach((ids, at) => {
    if (size + ids.length > PAGE) {
      reads.push([]);
      size = 0;
    }
    (reads[reads.length - 1] as number[]).push(at);
    size += ids.length;
  });
  return reads;
}

/** Groups the jobs that share bounds; one whose bounds hold nothing between goes there at once. */
function grouped(bounds: ReadonlyMap<string, Bounds>, base: readonly string[], placement: Placement): Group[] {
  const groups = new Map<string, Group>();
  for (const [id, around] of bounds) {
    if (around.before === around.after + 1) {
      placement.after.set(id, base[around.after] ?? null);
      continue;
    }
    const key = `${around.after}:${around.before}`;
    const group = groups.get(key) ?? { jobs: [], bounds: around };
    group.jobs.push(id);
    groups.set(key, group);
  }
  return [...groups.values()];
}

function isBetween(at: number | undefined, bounds: Bounds): boolean {
  return at !== undefined && at > bounds.after && at < bounds.before;
}

/**
 * A group's part of an answer: tighter bounds for each of its jobs. A job
 * the answer left out changed again and is checked again; bounds that did
 * not tighten, as when the base named no longer matches, are settled as
 * they stand, the job going after the last base id before it.
 */
function narrowGroup(answer: readonly string[], group: Group, index: ReadonlyMap<string, number>, base: readonly string[], placement: Placement): Map<string, Bounds> {
  const jobs = new Set(group.jobs);
  const inside = answer.filter((id) => jobs.has(id) || isBetween(index.get(id), group.bounds));
  const found = boundsIn(index, group.bounds.before, inside, jobs);
  const next = new Map<string, Bounds>();
  for (const id of group.jobs) {
    const around = found.get(id);
    if (around === undefined) {
      placement.again.push(id);
      continue;
    }
    const tighter = { after: Math.max(around.after, group.bounds.after), before: around.before };
    const isSame = tighter.after === group.bounds.after && tighter.before === group.bounds.before;
    if (isSame) {
      placement.after.set(id, base[tighter.after] ?? null);
    } else {
      next.set(id, tighter);
    }
  }
  return next;
}

/**
 * Narrows each job's bounds until nothing of the base is between them,
 * naming the base between its bounds, or samples of it, with the jobs,
 * several groups to a read of at most PAGE ids.
 */
async function narrowed(read: ReadOrder, base: readonly string[], index: ReadonlyMap<string, number>, first: Map<string, Bounds>, placement: Placement): Promise<void> {
  for (let bounds = first; bounds.size > 0; ) {
    const groups = grouped(bounds, base, placement);
    const named = groups.map((group) => namedOf(base, group));
    const next = new Map<string, Bounds>();
    for (const members of packed(named)) {
      const answer = await read(members.flatMap((at) => named[at] as string[]));
      members.forEach((at) => narrowGroup(answer, groups[at] as Group, index, base, placement).forEach((around, id) => next.set(id, around)));
    }
    bounds = next;
  }
}

/** Where the order read ends: whether it is all read, and the last id read, where the next page begins after. */
export interface ReadEnd {
  isComplete: boolean;
  last: string | undefined;
}

/** Jobs past the last row of `base` while more is to come: left to their page, unless the base lacks the last id read, when they go last and wait for it. */
function placePast(first: Map<string, Bounds>, base: readonly string[], end: ReadEnd, placement: Placement): void {
  const isEndHeld = base[base.length - 1] === end.last;
  for (const [id, around] of first) {
    if (around.before !== base.length || end.isComplete) {
      continue;
    }
    first.delete(id);
    if (isEndHeld) {
      placement.pastRead.push(id);
    } else {
      placement.after.set(id, base[base.length - 1] ?? null);
      placement.awaited.push(id);
    }
  }
}

/**
 * Where each touched job goes in `base`, the order read without them: one
 * read names them with samples of the base spread through it, and reads of
 * the base between the samples around each find its exact place.
 */
export async function placeTouched(read: ReadOrder, base: readonly string[], touched: readonly string[], end: ReadEnd): Promise<Placement> {
  const placement = noPlacement();
  const index = new Map(base.map((id, at) => [id, at]));
  const answer = await read([...touched, ...samplesOf(base, PAGE - touched.length)]);
  const first = boundsIn(index, base.length, answer, new Set(touched));
  first.forEach((_, id) => placement.matched.add(id));
  placePast(first, base, end, placement);
  await narrowed(read, base, index, first, placement);
  return placement;
}
