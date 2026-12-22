// Where changed jobs go in the order the window has read, found from the
// engine's own order of a few named jobs (`job.list` `ids`), so the window
// holds no sort rule of its own (FEATURES §5 "Sorting and order").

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

/** For each changed job in `answer`, the nearest ids of `base` around it in the engine's order. */
export function boundsIn(base: readonly string[], answer: readonly string[], changed: ReadonlySet<string>): Map<string, Bounds> {
  const index = new Map(base.map((id, at) => [id, at]));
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
  waiting.forEach((each) => found.set(each, { after, before: base.length }));
  return found;
}

/** The slot in `base` (0 to its length) a job goes to, from the engine's order of it among the ids between its bounds. */
export function slotIn(base: readonly string[], bounds: Bounds, answer: readonly string[], id: string): number {
  const index = new Map(base.map((each, at) => [each, at]));
  const ahead = answer.slice(0, Math.max(0, answer.indexOf(id)));
  const last = ahead.map((each) => index.get(each)).filter((at) => at !== undefined && at > bounds.after && at < bounds.before);
  return last.length === 0 ? bounds.after + 1 : Math.max(...(last as number[])) + 1;
}

/** `base` with each job put at its slot; jobs of one slot keep the order of `placed`. */
export function inserted(base: readonly string[], placed: ReadonlyArray<readonly [string, number]>): string[] {
  const at = new Map<number, string[]>();
  placed.forEach(([id, slot]) => at.set(slot, [...(at.get(slot) ?? []), id]));
  const order: string[] = [];
  base.forEach((id, slot) => order.push(...(at.get(slot) ?? []), id));
  order.push(...(at.get(base.length) ?? []));
  return order;
}
