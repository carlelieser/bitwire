// What the model tests of the job list's window learn from the engine's side
// of `job.list`, never from the window: which query's rows may show while
// reads are under way (FEATURES §5 "Reading the list": the rows shown stay
// until the first page of the new read comes), and whether a read from the
// top of the list in force has answered, after which a live sort's order is
// the order the list is read in.

import type { JobListParams, ListResult } from "../engine/rpc.gen";

/** A call made through the gate, numbered in the order made: as it is made, and as it answers or fails. */
export type GateEvent = { serial: number; params: JobListParams } & ({ kind: "sent" } | { kind: "answered"; result: ListResult } | { kind: "failed"; failure: unknown });

/** The same JSON for the same value, whatever order its keys were set in; `undefined` fields left out. */
function stable(value: unknown): string {
  if (Array.isArray(value)) {
    return `[${value.map(stable).join(",")}]`;
  }
  if (value !== null && typeof value === "object") {
    const entries = Object.entries(value).filter(([, each]) => each !== undefined);
    return `{${entries
      .sort(([left], [right]) => (left < right ? -1 : 1))
      .map(([key, each]) => `${JSON.stringify(key)}:${stable(each)}`)
      .join(",")}}`;
  }
  return JSON.stringify(value);
}

/** Which list a read is of: its view, filters, search, and sort, without what it names, pages from, or brings. */
export function queryKey(params: JobListParams | null): string {
  if (params === null) {
    return "nothing";
  }
  const { cursor: _cursor, ids: _ids, limit: _limit, fields: _fields, ...query } = params;
  return stable(query);
}

/** A read of the start of the order with its rows, as the first page of a read from the top is. */
function isFromTop(params: JobListParams): boolean {
  return params.cursor === undefined && params.ids === undefined && params.fields !== "ids";
}

export class ReadLog {
  /** The ids the engine answered under each list's params: the one shown, and the one asked for. */
  private readonly answered = new Map<string, Set<string>>();
  /** The list whose first page last came while it was the one asked for: the one whose rows show. */
  private shown = queryKey(null);
  /** The lists shown before first pages that came, until the window has surely taken those pages (`settled`): it may not have yet. */
  private readonly before = new Set<string>();
  private asked = queryKey(null);
  /** A read from the top of the list asked for answered since `takeFromTop`. */
  private isFromTop = false;
  /** The last read from the top made of the list asked for: one made before it is cut short, and its answer is not shown. */
  private lastTop = 0;
  /** A first page came that the window may not have taken yet. */
  private isTaking = false;
  /** A new list was asked for, or a read from the top made, while it might not have: the window may have dropped that page, so which list shows stays open until the next first page. */
  private isUnsure = false;

  /** The person set the list to `params`. */
  ask(params: JobListParams | null): void {
    const key = queryKey(params);
    if (key === this.asked) {
      return;
    }
    this.asked = key;
    this.isUnsure ||= this.isTaking;
    if (!this.answered.has(key)) {
      this.answered.set(key, new Set());
    }
    if (params === null) {
      this.shown = key;
    }
    this.forget();
  }

  /** Every answer let through has been taken: the rows shown are those of the last list whose first page came. */
  settled(): void {
    if (!this.isUnsure) {
      this.before.clear();
    }
    this.isTaking = false;
    this.forget();
  }

  private forget(): void {
    const kept = new Set([this.shown, this.asked, ...this.before]);
    [...this.answered.keys()].filter((each) => !kept.has(each)).forEach((each) => this.answered.delete(each));
  }

  /** A call was made through the gate, or answered, or failed; returns whether it is a read from the top of the list asked for, made now. */
  hear(event: GateEvent): boolean {
    const isAsked = queryKey(event.params) === this.asked;
    if (event.kind === "sent" && isAsked && isFromTop(event.params)) {
      this.lastTop = event.serial;
      this.isUnsure ||= this.isTaking;
      return true;
    }
    if (event.kind !== "answered" || !isAsked) {
      return false;
    }
    const ids = event.result.ids ?? event.result.jobs.map((job) => job.id);
    const set = this.answered.get(this.asked) ?? new Set();
    ids.forEach((id) => set.add(id));
    this.answered.set(this.asked, set);
    if (isFromTop(event.params) && event.serial === this.lastTop) {
      this.before.add(this.shown);
      this.shown = this.asked;
      this.isFromTop = true;
      this.isTaking = true;
      this.isUnsure = false;
    }
    return false;
  }

  /** Whether the engine listed `id` under the list whose rows show. */
  isOfShown(id: string): boolean {
    const isOf = (key: string) => this.answered.get(key)?.has(id) ?? false;
    return isOf(this.shown) || [...this.before].some(isOf);
  }

  /** Whether a read from the top answered since last asked, and forgets it. */
  takeFromTop(): boolean {
    const was = this.isFromTop;
    this.isFromTop = false;
    return was;
  }
}
