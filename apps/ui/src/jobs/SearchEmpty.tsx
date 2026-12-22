// A search that lists nothing says so, or says why the engine would not run it
// (FEATURES §5 "Empty states").

import { SearchX } from "lucide-solid";

import { Button } from "../components";
import { noResultsText } from "./searchText";

export interface SearchEmptyProps {
  query: string;
  /** Present when the engine refused the query. */
  refusal: string | undefined;
  /** Names this element, for the field that describes itself by it. */
  id: string;
  onClear: () => void;
}

export function SearchEmpty(props: SearchEmptyProps) {
  return (
    <div class="empty-state">
      <SearchX size={20} stroke-width={1.75} aria-hidden={true} />
      <p id={props.id} class="search-result-text" role={props.refusal === undefined ? undefined : "alert"}>
        {props.refusal ?? noResultsText(props.query)}
      </p>
      <Button variant="primary" onClick={() => props.onClear()}>
        Clear search
      </Button>
    </div>
  );
}
