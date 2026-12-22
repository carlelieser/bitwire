// The job list's search field (FEATURES §5 "Job list"): ⌘/Ctrl+F focuses it,
// Esc clears it, and ↓ goes on into the results.

import { Search, X } from "lucide-solid";
import { onCleanup, Show } from "solid-js";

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

/** A sheet or dialog already holds the window; ⌘/Ctrl+F waits for it to close. */
const isDialogShowing = () => document.querySelector('[role="dialog"], [role="alertdialog"]') !== null;

/** ⌘/Ctrl+F, unless a dialog is open. */
function createFocusShortcut(isMac: boolean, focus: () => void) {
  const onKey = (event: KeyboardEvent) => {
    const isModifier = isMac ? event.metaKey : event.ctrlKey;
    if (event.key.toLowerCase() === "f" && isModifier && !event.altKey && !event.shiftKey && !isDialogShowing()) {
      event.preventDefault();
      focus();
    }
  };
  document.addEventListener("keydown", onKey);
  onCleanup(() => document.removeEventListener("keydown", onKey));
}

export function SearchField(props: SearchFieldProps) {
  let input: HTMLInputElement | undefined;
  const focus = () => (input?.focus(), input?.select());
  createFocusShortcut(props.isMac, focus);
  const onKeyDown = (event: KeyboardEvent) => {
    const isEnter = event.key === "ArrowDown" || event.key === "Enter";
    const isEscape = event.key === "Escape";
    if (isEscape && props.value !== "") {
      props.onInput("");
    } else if (isEscape || isEnter) {
      props.onLeave();
    } else {
      return;
    }
    event.preventDefault();
    event.stopPropagation();
  };
  return (
    <div class="search-field" role="search" data-busy={props.isBusy ? "" : undefined}>
      <Search class="search-icon" size={14} stroke-width={1.75} aria-hidden={true} />
      <input
        ref={(element) => (input = element, props.attach(element))}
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
        onKeyDown={onKeyDown}
      />
      <Show when={props.value !== ""} fallback={<kbd class="search-key">{searchKey(props.isMac)}</kbd>}>
        <button type="button" class="search-clear" aria-label="Clear search field" onClick={() => (props.onInput(""), input?.focus())}>
          <X size={14} stroke-width={1.75} aria-hidden={true} />
        </button>
      </Show>
    </div>
  );
}
