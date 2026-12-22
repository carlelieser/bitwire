// The job list's filters (FEATURES F-3.4, §5 "Job list"): what the Filter
// popover holds, as typed, and the `job.list` params it stands for.

import type { JobListParams, JobState, JobView } from "../engine/rpc.gen";
import type { View } from "../sidebar/views";
import { type SizeBase, type ViewState, viewState } from "./format";

/** The params a filter narrows `job.list` by; a key is present only when its filter is on. */
export type FilterParams = Pick<JobListParams, "states" | "queue" | "category" | "addedSince" | "addedBefore" | "minSize" | "maxSize">;

export type SizeUnit = "KB" | "MB" | "GB";

/** Each unit's power of the size base. */
export const SIZE_UNITS: Readonly<Record<SizeUnit, number>> = { KB: 1, MB: 2, GB: 3 };

/** What the popover holds, as typed: dates as `YYYY-MM-DD`, sizes as an amount in `unit`; an empty text or queue is no filter. */
export interface JobFilters {
  states: readonly ViewState[];
  queue: string;
  category: string;
  addedFrom: string;
  addedTo: string;
  minSize: string;
  maxSize: string;
  unit: SizeUnit;
}

export const NO_FILTERS: JobFilters = { states: [], queue: "", category: "", addedFrom: "", addedTo: "", minSize: "", maxSize: "", unit: "MB" };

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
  /** The filters in force: state, queue, category, date added, and size count one each. */
  count: number;
  problems: FilterProblems;
}

export const DATE_PROBLEM = "Enter dates as year, month, and day.";
export const DATE_YEAR_PROBLEM = "Enter a year with four digits, from 1000 to 9999.";
export const DATE_ORDER_PROBLEM = "The first date is after the last.";
export const NOT_A_SIZE = "Enter a number, such as 5 or 1.5.";
export const SIZE_ORDER_PROBLEM = "The smallest size is larger than the largest.";

/** Every engine state, as keys, so a state the engine adds does not compile until it is listed here. */
const ENGINE_STATES: Record<JobState, true> = { queued: true, starting: true, resolving: true, active: true, waiting: true, verifying: true, post_processing: true, complete: true, failed: true, paused: true };
const EVERY_STATE = Object.keys(ENGINE_STATES) as JobState[];

const DAY_TEXT = /^(\d+)-(\d{2})-(\d{2})$/;
const AMOUNT_TEXT = /^(\d+\.?\d*|\.\d+)$/;
const MIN_YEAR = 1000;

/** What is wrong with a day's text, or `undefined` for a day that exists in the years the filter accepts. */
function dayProblem(text: string): string | undefined {
  const parts = DAY_TEXT.exec(text);
  if (parts === null) {
    return DATE_PROBLEM;
  }
  const [year, month, day] = [Number(parts[1]), Number(parts[2]), Number(parts[3])];
  if ((parts[1] ?? "").length !== 4 || year < MIN_YEAR) {
    return DATE_YEAR_PROBLEM;
  }
  const isReal = month >= 1 && month <= 12 && new Date(year, month - 1, day).getDate() === day;
  return isReal ? undefined : DATE_PROBLEM;
}

/** The start of the day in the person's time zone, in Unix seconds; the text must be a day `dayProblem` accepts. */
function dayStart(text: string, daysAfter: number): number {
  const [year, month, day] = text.split("-").map(Number) as [number, number, number];
  return new Date(year, month - 1, day + daysAfter).getTime() / 1000;
}

/** The first problem of the two dates' text, and which of the two have one. */
function dateTextProblem(filters: JobFilters): FilterProblem | undefined {
  const problems = [filters.addedFrom, filters.addedTo].map((text) => (text === "" ? undefined : dayProblem(text)));
  const text = problems.find((problem) => problem !== undefined);
  return text === undefined ? undefined : { text, ends: BOTH_ENDS.filter((_, index) => problems[index] !== undefined) };
}

function dateParams(filters: JobFilters): { params: FilterParams; problem?: FilterProblem } {
  const problem = dateTextProblem(filters);
  if (problem !== undefined) {
    return { params: {}, problem };
  }
  const since = filters.addedFrom === "" ? undefined : dayStart(filters.addedFrom, 0);
  const before = filters.addedTo === "" ? undefined : dayStart(filters.addedTo, 1);
  if (since !== undefined && before !== undefined && since >= before) {
    return { params: {}, problem: { text: DATE_ORDER_PROBLEM, ends: BOTH_ENDS } };
  }
  return { params: { ...(since === undefined ? {} : { addedSince: since }), ...(before === undefined ? {} : { addedBefore: before }) } };
}

/** The bytes an amount in `unit` is; `NaN` for text that is no amount. */
function bytesOf(text: string, filters: JobFilters, base: SizeBase): number {
  const amount = text.trim().replace(",", ".");
  if (!AMOUNT_TEXT.test(amount)) {
    return Number.NaN;
  }
  const bytes = Math.round(Number(amount) * base ** SIZE_UNITS[filters.unit]);
  return Number.isSafeInteger(bytes) ? bytes : Number.NaN;
}

function sizeParams(filters: JobFilters, base: SizeBase): { params: FilterParams; problem?: FilterProblem } {
  const min = filters.minSize.trim() === "" ? undefined : bytesOf(filters.minSize, filters, base);
  const max = filters.maxSize.trim() === "" ? undefined : bytesOf(filters.maxSize, filters, base);
  const ends = badEnds(min, max);
  if (ends.length > 0) {
    return { params: {}, problem: { text: NOT_A_SIZE, ends } };
  }
  if (min !== undefined && max !== undefined && min > max) {
    return { params: {}, problem: { text: SIZE_ORDER_PROBLEM, ends: BOTH_ENDS } };
  }
  return { params: { ...(min === undefined ? {} : { minSize: min }), ...(max === undefined ? {} : { maxSize: max }) } };
}

/** The engine states the sidebar's states stand for. */
export function engineStates(states: readonly ViewState[]): JobState[] {
  return EVERY_STATE.filter((state) => states.includes(viewState(state)));
}

function statesParams(states: readonly ViewState[]): FilterParams {
  return states.length === 0 ? {} : { states: engineStates(states) };
}

/** The params the filters stand for, how many are in force, and what is wrong with the text of those that are not. */
export function resolveFilters(filters: JobFilters, base: SizeBase): ResolvedFilters {
  const date = dateParams(filters);
  const size = sizeParams(filters, base);
  const params: FilterParams = { ...statesParams(filters.states), ...(filters.queue === "" ? {} : { queue: filters.queue }), ...(filters.category === "" ? {} : { category: filters.category }), ...date.params, ...size.params };
  const groups = [params.states, params.queue, params.category, params.addedSince ?? params.addedBefore, params.minSize ?? params.maxSize];
  return {
    params,
    count: groups.filter((group) => group !== undefined).length,
    problems: { ...(date.problem === undefined ? {} : { date: date.problem }), ...(size.problem === undefined ? {} : { size: size.problem }) },
  };
}

/**
 * The filters once `view` is chosen. A state view is one state and a category
 * view one category, so the popover has no control for that filter; the one set
 * before would apply unseen, and goes. Anything else is kept as it is.
 */
export function filtersForView(filters: JobFilters, view: View): JobFilters {
  if (view.kind === "state" && filters.states.length > 0) {
    return { ...filters, states: [] };
  }
  if (view.kind === "category" && filters.category !== "") {
    return { ...filters, category: "" };
  }
  return filters;
}

/** Whether the popover holds nothing: no filter, and no text left in a field. */
export function isUnfiltered(filters: JobFilters): boolean {
  const texts = [filters.queue, filters.category, filters.addedFrom, filters.addedTo, filters.minSize, filters.maxSize];
  return filters.states.length === 0 && texts.every((text) => text === "");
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
    const isInCategory = params.category === undefined || params.category === job.category;
    return isInState && isInQueue && isInCategory && isAddedAllowed(job.createdAt, params) && isSizeAllowed(job.totalBytes, params);
  };
}

/** The filter the popover's fields stand for, resolved when asked: the days are those of the time zone now, so a change of zone shows at the next ask. The same function comes back while neither the fields nor the zone changed. */
export function filterSource(filters: () => JobFilters, base: SizeBase): () => ((job: JobView) => boolean) | null {
  let cached: { fields: JobFilters; zone: string; test: ((job: JobView) => boolean) | null } | undefined;
  return () => {
    const fields = filters();
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
    if (cached?.fields !== fields || cached.zone !== zone) {
      const { params, count } = resolveFilters(fields, base);
      cached = { fields, zone, test: count === 0 ? null : jobPredicate(params) };
    }
    return cached.test;
  };
}

/** Resolves the fields when asked: the days are those of the time zone now, so a change of zone shows at the next ask. The same answer comes back while neither the fields nor the zone changed. */
export function filterResolver(base: SizeBase): (fields: JobFilters) => ResolvedFilters {
  let cached: { fields: JobFilters; zone: string; resolved: ResolvedFilters } | undefined;
  return (fields) => {
    const zone = Intl.DateTimeFormat().resolvedOptions().timeZone;
    if (cached?.fields !== fields || cached.zone !== zone) {
      cached = { fields, zone, resolved: resolveFilters(fields, base) };
    }
    return cached.resolved;
  };
}
