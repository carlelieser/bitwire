// What sits above the job list: the title with its search field, the banners,
// and what an empty list says.

import { type Accessor, createEffect, createSignal, Show, untrack } from "solid-js";

import { Banner } from "../components";
import { type View, viewName } from "../sidebar/views";
import type { JobsData } from "./data";
import { isEmptyKnown } from "./empty";
import { EmptyState } from "./EmptyState";
import { FilterPopover } from "./FilterPopover";
import type { createSearchFocus } from "./searchFocus";
import type { JobListView } from "./listLive";
import { SearchEmpty } from "./SearchEmpty";
import { SearchField } from "./SearchField";
import { resultsAnnouncement, titleCount } from "./searchText";
import { ViewTitle } from "./ViewTitle";

const RESULT_ID = "search-result";
/** An action that waited for the list to place the selected jobs was let go (FEATURES §5 "Sorting and order"). */
export const LET_GO = "The action wasn't done: it was waiting for the list to read which selected downloads it acts on.";

export interface ListTopProps {
  data: JobsData;
  search: JobListView;
  focus: ReturnType<typeof createSearchFocus>;
  view: View;
  isMac: boolean;
  onAdd: (queue?: string) => void;
  onResumeAll: () => void;
}

/**
 * What a screen reader hears of a search or filter: the count, once, when
 * its answer is read; events that change the count later say nothing, as
 * the title shows it.
 */
function createAnnouncement(search: JobListView): Accessor<string> {
  const [text, setText] = createSignal("");
  let announced: string | null = null;
  createEffect(() => {
    if (search.phase() !== "results") {
      announced = null;
      return setText("");
    }
    const answer = search.answered();
    if (answer !== null && answer !== announced) {
      announced = answer;
      setText(resultsAnnouncement(untrack(() => search.total() ?? 0)));
    }
  });
  return text;
}

export function ListTop(props: ListTopProps) {
  const { data, search } = props;
  const rows = () => search.ids().length;
  const clear = () => (search.clear(), props.focus.focusField());
  const clearFilters = () => (search.clearFilters(), props.focus.focusField());
  const isShowingResults = () => search.phase() === "results";
  const isEmptyViewShown = () => {
    const isKnown = data.counts() !== null && isEmptyKnown(props.view, data.hasHadJobs());
    return !search.isActive() && isKnown && search.total() === 0;
  };
  const matches = () => search.total() ?? 0;
  const announcement = createAnnouncement(search);
  const count = () => titleCount(isShowingResults() ? matches() : undefined, search.isActive() ? search.viewTotal() : search.total());
  return (
    <>
      <ViewTitle name={viewName(props.view, { queues: data.queueNames(), categories: data.categoryLabels() })} count={count()} onAdd={props.onAdd}>
        <SearchField
          value={search.text()}
          isMac={props.isMac}
          isBusy={search.isReading()}
          describedBy={search.problem().refusal === undefined ? undefined : RESULT_ID}
          onInput={search.change}
          onLeave={props.focus.enterList}
          attach={props.focus.attachField}
        />
        <FilterPopover filters={search.filters()} resolved={search.resolved()} queues={data.queueNames()} categories={data.categories()} isStateView={props.view.kind === "state"} isCategoryView={props.view.kind === "category"} onChange={search.setFilters} onClear={search.clearFilters} />
      </ViewTitle>
      <p class="search-announcement" role="status" aria-live="polite">
        {announcement()}
      </p>
      <Show when={data.failure()}>{(message) => <Banner severity="danger">{message()}</Banner>}</Show>
      <Show when={search.problem().banner}>{(message) => <Banner severity="danger">{message()}</Banner>}</Show>
      <Show when={search.isLetGo()}>
        <Banner severity="info">{LET_GO}</Banner>
      </Show>
      <Show when={search.isActive() && rows() === 0}>
        <SearchEmpty id={RESULT_ID} phase={search.phase()} query={search.query()} isFiltered={search.isFiltered()} refusal={search.problem().refusal} onClear={clear} onClearFilters={clearFilters} />
      </Show>
      <Show when={isEmptyViewShown()}>
        <EmptyState view={props.view} hasPaused={(data.counts()?.states.paused ?? 0) > 0} hasHadJobs={data.hasHadJobs() === true} isMac={props.isMac} onAdd={props.onAdd} onResumeAll={props.onResumeAll} />
      </Show>
    </>
  );
}
