// The job list's search field (FEATURES §5 "Job list"): ⌘/Ctrl+F focuses it,
// Esc clears it, and ↓ goes on into the results.

import { Search, X } from "lucide-solid";
import { Show } from "solid-js";

import { createFocusShortcut, handleFieldKey } from "./searchKeys";
import { searchKey } from "./searchText";
import "./search.css";

export interface SearchFieldProps {
  value: string;
  isMac: boolean;
  /** Results are on their way. */
  isBusy: boolean;
  /** Names the element that says why the query was refused. */
  describedBy: string | undefined;
  onInput: (text: string) => void;
  /** Esc in an empty field, or ↓ or Enter: on to the list. */
  onLeave: () => void;
  attach: (input: HTMLInputElement) => void;
}

function SearchInput(props: SearchFieldProps) {
  const actions = { clear: () => props.onInput(""), leave: () => props.onLeave() };
  return (
    <input
      ref={props.attach}
      type="text"
      role="searchbox"
      class="search-input"
      placeholder="Search"
      aria-label="Search downloads"
      aria-keyshortcuts={props.isMac ? "Meta+F" : "Control+F"}
      aria-describedby={props.describedBy}
      aria-invalid={props.describedBy === undefined ? undefined : true}
      autocomplete="off"
      spellcheck={false}
      value={props.value}
      onInput={(event) => props.onInput(event.currentTarget.value)}
      onKeyDown={(event) => handleFieldKey(event, props.value, actions)}
    />
  );
}

export function SearchField(props: SearchFieldProps) {
  let input: HTMLInputElement | undefined;
  createFocusShortcut(props.isMac, () => (input?.focus(), input?.select()));
  const clear = () => (props.onInput(""), input?.focus());
  return (
    <div class="search-field" role="search" data-busy={props.isBusy ? "" : undefined}>
      <Search class="search-icon" size={14} stroke-width={1.75} aria-hidden={true} />
      <SearchInput {...props} attach={(element) => (input = element, props.attach(element))} />
      <Show when={props.value !== ""} fallback={<kbd class="search-key">{searchKey(props.isMac)}</kbd>}>
        <button type="button" class="search-clear" aria-label="Clear search field" onClick={clear}>
          <X size={14} stroke-width={1.75} aria-hidden={true} />
        </button>
      </Show>
    </div>
  );
}
