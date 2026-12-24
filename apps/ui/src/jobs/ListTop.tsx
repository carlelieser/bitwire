// What sits above the job list: the title with its search field, the banners,
// and what an empty list says.

import { Show } from "solid-js";

import { Banner } from "../components";
import { type View, viewName } from "../sidebar/views";
import type { JobsData } from "./data";
import { isEmptyKnown } from "./empty";
import { EmptyState } from "./EmptyState";
import { FilterPopover } from "./FilterPopover";
import type { createSearchFocus } from "./searchFocus";
import type { JobSearchView } from "./searchLive";
import { SearchEmpty } from "./SearchEmpty";
import { SearchField } from "./SearchField";
import { readingCount, resultsAnnouncement, titleCount } from "./searchText";
import { ViewTitle } from "./ViewTitle";

const RESULT_ID = "search-result";

export interface ListTopProps {
  data: JobsData;
  search: JobSearchView;
  focus: ReturnType<typeof createSearchFocus>;
  view: View;
  isMac: boolean;
  onAdd: (queue?: string) => void;
  onResumeAll: () => void;
}

export function ListTop(props: ListTopProps) {
  const { data, search } = props;
  const rows = () => (data.refresh.revision(), data.table.size);
  const clear = () => (search.clear(), props.focus.focusField());
  const clearFilters = () => (search.clearFilters(), props.focus.focusField());
  const isShowingResults = () => search.phase() === "results";
  const isEmptyViewShown = () => {
    const isKnown = data.isLoaded() && data.counts() !== null && isEmptyKnown(props.view, data.hasHadJobs());
    return !search.isActive() && isKnown && rows() === 0;
  };
  const members = () => (data.refresh.revision(), data.table.members);
  const announcement = () => (search.phase() === "results" && !search.isReading() ? resultsAnnouncement(members()) : "");
  const count = () => {
    const text = titleCount(isShowingResults() ? members() : undefined, data.viewCount());
    return isShowingResults() && search.isReading() ? readingCount(text) : text;
  };
  return (
    <>
      <ViewTitle name={viewName(props.view, { queues: data.queueNames(), categories: data.categoryLabels() })} count={count()} onAdd={props.onAdd}>
        <SearchField
          value={search.text()}
          isMac={props.isMac}
          isBusy={search.isReading()}
          describedBy={search.refusalText() === undefined ? undefined : RESULT_ID}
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
      <Show when={search.failureText()}>{(message) => <Banner severity="danger">{message()}</Banner>}</Show>
      <Show when={search.isActive() && rows() === 0}>
        <SearchEmpty id={RESULT_ID} phase={search.phase()} query={search.query()} isFiltered={search.isFiltered()} refusal={search.refusalText()} onClear={clear} onClearFilters={clearFilters} />
      </Show>
      <Show when={isEmptyViewShown()}>
        <EmptyState view={props.view} hasPaused={(data.counts()?.states.paused ?? 0) > 0} hasHadJobs={data.hasHadJobs() === true} isMac={props.isMac} onAdd={props.onAdd} onResumeAll={props.onResumeAll} />
      </Show>
    </>
  );
}
