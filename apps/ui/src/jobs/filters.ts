// The job list's filters (FEATURES F-3.4, §5 "Job list"): what the Filter
// popover holds, as typed, and the `job.list` params it stands for.

import type { JobListParams, JobState } from "../engine/rpc.gen";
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

/** What is wrong with a filter's text; a filter with a problem is not applied. */
export interface FilterProblems {
  date?: string;
  size?: string;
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

const EVERY_STATE: readonly JobState[] = ["queued", "starting", "resolving", "active", "waiting", "verifying", "post_processing", "complete", "failed", "paused"];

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

function dateParams(filters: JobFilters): { params: FilterParams; problem?: string } {
  const since = filters.addedFrom === "" ? undefined : dayStart(filters.addedFrom, 0);
  const before = filters.addedTo === "" ? undefined : dayStart(filters.addedTo, 1);
  if (Number.isNaN(since) || Number.isNaN(before)) {
    return { params: {}, problem: DATE_PROBLEM };
  }
  if (since !== undefined && before !== undefined && since >= before) {
    return { params: {}, problem: DATE_ORDER_PROBLEM };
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

function sizeParams(filters: JobFilters, base: SizeBase): { params: FilterParams; problem?: string } {
  const min = filters.minSize === "" ? undefined : bytesOf(filters.minSize, filters, base);
  const max = filters.maxSize === "" ? undefined : bytesOf(filters.maxSize, filters, base);
  if (Number.isNaN(min) || Number.isNaN(max)) {
    return { params: {}, problem: NOT_A_SIZE };
  }
  if (min !== undefined && max !== undefined && min > max) {
    return { params: {}, problem: SIZE_ORDER_PROBLEM };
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

/** Whether any param is in force. */
export function hasFilterParams(params: FilterParams): boolean {
  return Object.keys(params).length > 0;
}

/** Whether two sets of params ask the engine the same. */
export function sameFilterParams(left: FilterParams, right: FilterParams): boolean {
  return JSON.stringify(left) === JSON.stringify(right);
}
