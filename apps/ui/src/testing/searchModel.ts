// A `JobSearch` over a `job.list` that answers when the test says so.

import { vi } from "vitest";

import type { EngineApi, JobListParams, JobView, ListResult } from "../engine/rpc.gen";
import type { Touch } from "../jobs/jobTouch";
import { JobSearch, SEARCH_DEBOUNCE_MS } from "../jobs/search";
import type { SearchEvent } from "../jobs/searchEvents";
import type { SearchState } from "../jobs/searchState";

/** An event that says a job changed in the ways given; its name by default. */
export function changed(id: string, createdAt: number, what: Partial<Touch> = { isName: true }): SearchEvent {
  return { kind: "changed", touch: { id, createdAt, isName: false, isState: false, isQueue: false, isSize: false, ...what } };
}

export const found = (...ids: string[]): ListResult => ({ jobs: ids.map((id) => ({ id }) as JobView) });

export function harness() {
  const calls: { params: JobListParams; answer: (result: ListResult | Error) => void }[] = [];
  const api = {
    jobList: (params: JobListParams) =>
      new Promise<ListResult>((resolve, reject) => {
        calls.push({ params, answer: (result) => (result instanceof Error ? reject(result) : resolve(result)) });
      }),
  } as unknown as EngineApi;
  const states: SearchState[] = [];
  const search = new JobSearch(api, (state) => states.push(state));
  const latest = () => states.at(-1) as SearchState;
  const answer = async (result: ListResult | Error, call = calls.length - 1) => {
    calls[call]?.answer(result);
    await vi.advanceTimersByTimeAsync(0);
  };
  const pause = (ms = SEARCH_DEBOUNCE_MS) => vi.advanceTimersByTimeAsync(ms);
  return { search, calls, states, latest, answer, pause };
}
