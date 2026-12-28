import { Search, SearchX } from "lucide-solid";
import { Show } from "solid-js";

import { Button } from "../components";
import { message } from "../i18n";
import type { SearchPhase } from "./search";
import { failedText, noResultsText, pendingText } from "./searchText";

export interface SearchEmptyProps {
  phase: SearchPhase;
  query: string;
  /** Filters are on. */
  isFiltered: boolean;
  /** Present when the engine refused the query. */
  refusal: string | undefined;
  /** Names this element, for the field that describes itself by it. */
  id: string;
  onClear: () => void;
  onClearFilters: () => void;
}

function wording(props: SearchEmptyProps): string {
  if (props.phase === "pending") {
    return pendingText();
  }
  return props.phase === "failed" ? failedText() : (props.refusal ?? noResultsText(props.query, props.isFiltered));
}

export function SearchEmpty(props: SearchEmptyProps) {
  const isPending = () => props.phase === "pending";
  return (
    <div class="empty-state">
      <Show when={isPending()} fallback={<SearchX size={20} stroke-width={1.75} aria-hidden={true} />}>
        <Search size={20} stroke-width={1.75} aria-hidden={true} />
      </Show>
      <p id={props.id} class="search-result-text" role={props.refusal === undefined ? undefined : "alert"}>
        {wording(props)}
      </p>
      <Show when={!isPending() && props.query !== ""}>
        <Button variant="primary" onClick={() => props.onClear()}>
          {message("jobs-search-clear")}
        </Button>
      </Show>
      <Show when={!isPending() && props.isFiltered}>
        <Button variant={props.query === "" ? "primary" : "secondary"} onClick={() => props.onClearFilters()}>
          {message("jobs-search-clear-filters")}
        </Button>
      </Show>
    </div>
  );
}
