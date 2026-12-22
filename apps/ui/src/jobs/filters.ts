// The job list's filters (FEATURES F-3.4, §5 "Job list"): what the Filter
// popover holds, as typed, and the `job.list` params it stands for.

import type { JobListParams, JobState, JobView } from "../engine/rpc.gen";
import { type SizeBase, type ViewState, viewState } from "./format";

/** The params a filter narrows `job.list` by; a key is present only when its filter is on. */
export type FilterParams = Pick<JobListParams, "states" | "queue" | "addedSince" | "addedBefore" | "minSize" | "maxSize">;

export type SizeUnit = "KB" | "MB" | "GB";

/** Each unit's power of the size base. */
export const SIZE_UNITS: Readonly<Record<SizeUnit, number>> = { KB: 1, MB: 2, GB: 3 };

/** What the popover holds, as typed: dates as `YYYY-MM-DD`, sizes as an amount in `unit`; an empty text or queue is no filter. */
export interface JobFilters {
  states: readonly ViewState[];
  queue: string;
  addedFrom: string;
  addedTo: string;
  minSize: string;
  maxSize: string;
  unit: SizeUnit;
}

export const NO_FILTERS: JobFilters = { states: [], queue: "", addedFrom: "", addedTo: "", minSize: "", maxSize: "", unit: "MB" };

/** The two inputs of a range. */
export type RangeEnd = "first" | "last";

/** What is wrong with a range's text and in which of its inputs. */
export interface FilterProblem {
  text: string;
  ends: readonly RangeEnd[];
}

/** What is wrong with a filter's text; a filter with a problem is not applied. */
export interface FilterProblems {
  date?: FilterProblem;
  size?: FilterProblem;
}

const BOTH_ENDS: readonly RangeEnd[] = ["first", "last"];

/** The ends of a range whose value is not a number. */
function badEnds(first: number | undefined, last: number | undefined): RangeEnd[] {
  return [...(Number.isNaN(first) ? ["first" as const] : []), ...(Number.isNaN(last) ? ["last" as const] : [])];
}

export interface ResolvedFilters {
  params: FilterParams;
  /** The filters in force: state, queue, date added, and size count one each. */
  count: number;
  problems: FilterProblems;
}

export const DATE_PROBLEM = "Enter dates as year, month, and day.";
export const DATE_ORDER_PROBLEM = "The first date is after the last.";
export const NOT_A_SIZE = "Enter a number, such as 5 or 1.5.";
export const SIZE_ORDER_PROBLEM = "The smallest size is larger than the largest.";

/** Every engine state, as keys, so a state the engine adds does not compile until it is listed here. */
const ENGINE_STATES: Record<JobState, true> = { queued: true, starting: true, resolving: true, active: true, waiting: true, verifying: true, post_processing: true, complete: true, failed: true, paused: true };
const EVERY_STATE = Object.keys(ENGINE_STATES) as JobState[];

const DAY_TEXT = /^(\d{4})-(\d{2})-(\d{2})$/;
const AMOUNT_TEXT = /^\d+(\.\d+)?$/;

/** The start of the day in the person's time zone, in Unix seconds; `NaN` for text that is no day. */
function dayStart(text: string, daysAfter: number): number {
  const parts = DAY_TEXT.exec(text);
  if (parts === null) {
    return Number.NaN;
  }
  const [year, month, day] = [Number(parts[1]), Number(parts[2]), Number(parts[3])];
  const start = new Date(year, month - 1, day + daysAfter);
  const isReal = new Date(year, month - 1, day).getDate() === day;
  return isReal ? start.getTime() / 1000 : Number.NaN;
}

function dateParams(filters: JobFilters): { params: FilterParams; problem?: FilterProblem } {
  const since = filters.addedFrom === "" ? undefined : dayStart(filters.addedFrom, 0);
  const before = filters.addedTo === "" ? undefined : dayStart(filters.addedTo, 1);
  const ends = badEnds(since, before);
  if (ends.length > 0) {
    return { params: {}, problem: { text: DATE_PROBLEM, ends } };
  }
  if (since !== undefined && before !== undefined && since >= before) {
    return { params: {}, problem: { text: DATE_ORDER_PROBLEM, ends: BOTH_ENDS } };
  }
  return { params: { ...(since === undefined ? {} : { addedSince: since }), ...(before === undefined ? {} : { addedBefore: before }) } };
}

/** The bytes an amount in `unit` is; `NaN` for text that is no amount. */
function bytesOf(text: string, filters: JobFilters, base: SizeBase): number {
  if (!AMOUNT_TEXT.test(text)) {
    return Number.NaN;
  }
  const bytes = Math.round(Number(text) * base ** SIZE_UNITS[filters.unit]);
  return Number.isSafeInteger(bytes) ? bytes : Number.NaN;
}

function sizeParams(filters: JobFilters, base: SizeBase): { params: FilterParams; problem?: FilterProblem } {
  const min = filters.minSize === "" ? undefined : bytesOf(filters.minSize, filters, base);
  const max = filters.maxSize === "" ? undefined : bytesOf(filters.maxSize, filters, base);
  const ends = badEnds(min, max);
  if (ends.length > 0) {
    return { params: {}, problem: { text: NOT_A_SIZE, ends } };
  }
  if (min !== undefined && max !== undefined && min > max) {
    return { params: {}, problem: { text: SIZE_ORDER_PROBLEM, ends: BOTH_ENDS } };
  }
  return { params: { ...(min === undefined ? {} : { minSize: min }), ...(max === undefined ? {} : { maxSize: max }) } };
}

function statesParams(states: readonly ViewState[]): FilterParams {
  return states.length === 0 ? {} : { states: EVERY_STATE.filter((state) => states.includes(viewState(state))) };
}

/** The params the filters stand for, how many are in force, and what is wrong with the text of those that are not. */
export function resolveFilters(filters: JobFilters, base: SizeBase): ResolvedFilters {
  const date = dateParams(filters);
  const size = sizeParams(filters, base);
  const params: FilterParams = { ...statesParams(filters.states), ...(filters.queue === "" ? {} : { queue: filters.queue }), ...date.params, ...size.params };
  const groups = [params.states, params.queue, params.addedSince ?? params.addedBefore, params.minSize ?? params.maxSize];
  return {
    params,
    count: groups.filter((group) => group !== undefined).length,
    problems: { ...(date.problem === undefined ? {} : { date: date.problem }), ...(size.problem === undefined ? {} : { size: size.problem }) },
  };
}

/** Whether the popover holds nothing: no filter, and no text left in a field. */
export function isUnfiltered(filters: JobFilters): boolean {
  return JSON.stringify(filters) === JSON.stringify({ ...NO_FILTERS, unit: filters.unit });
}

/** Whether the total size is inside the bounds; a job of unknown size is outside any bound, 0 included. */
function isSizeAllowed(totalBytes: number | undefined, params: FilterParams): boolean {
  if (params.minSize === undefined && params.maxSize === undefined) {
    return true;
  }
  return totalBytes !== undefined && totalBytes >= (params.minSize ?? 0) && totalBytes <= (params.maxSize ?? Number.POSITIVE_INFINITY);
}

/** `addedSince` is included, `addedBefore` is not. */
function isAddedAllowed(createdAt: number, params: FilterParams): boolean {
  return createdAt >= (params.addedSince ?? Number.NEGATIVE_INFINITY) && createdAt < (params.addedBefore ?? Number.POSITIVE_INFINITY);
}

/** What the engine's `job.list` keeps for these params, decided from the job alone (ARCHITECTURE §9.2). */
export function jobPredicate(params: FilterParams): (job: JobView) => boolean {
  return (job) => {
    const isInState = params.states === undefined || params.states.includes(job.state);
    const isInQueue = params.queue === undefined || params.queue === job.queue;
    return isInState && isInQueue && isAddedAllowed(job.createdAt, params) && isSizeAllowed(job.totalBytes, params);
  };
}
