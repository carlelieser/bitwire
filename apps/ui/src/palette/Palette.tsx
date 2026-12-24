import { ArrowRight, CircleCheck, Download, History, Plus, Puzzle, Zap } from "lucide-solid";
import { createEffect, createMemo, createSignal, For, onMount, Show, untrack } from "solid-js";
import { Dynamic } from "solid-js/web";

import { CommandSurface } from "../components";
import { isComposingKey } from "../components/composition";
import { createDownloads } from "./downloads";
import { type GroupName, type Item, nextEnabled, results, type Sources } from "./model";
import "./palette.css";

export interface PaletteProps {
  isOpen: boolean;
  onClose: () => void;
  sources: () => Sources;
  /** Ids of the commands run last. */
  recent: () => readonly string[];
  onChoose: (item: Item) => void;
}

interface Row {
  item: Item;
  /** Set on the first row of a group. */
  heading?: GroupName;
}

const MAX_ROWS = 8;

const ICONS: Record<GroupName, typeof Zap> = { Top: Plus, Recent: History, Selection: CircleCheck, Downloads: Download, "Go to": ArrowRight, Commands: Zap, "Plugin actions": Puzzle };

function withHeadings(items: readonly Item[]): Row[] {
  return items.map((item, index) => ({ item, heading: item.group !== "Top" && item.group !== items[index - 1]?.group ? item.group : undefined }));
}

/** The fallback row is the offer of a search, not a result of one. */
function countText(items: readonly Item[]): string {
  const count = items.length;
  return items.every((item) => item.isFallback || item.isDisabled) ? "No matches" : `${count} ${count === 1 ? "result" : "results"}`;
}

/** Type a command or search downloads (FEATURES §5 "Command palette"). */
export function Palette(props: PaletteProps) {
  return (
    <CommandSurface label="Command palette" isOpen={props.isOpen} onClose={props.onClose}>
      <Show when={props.isOpen}>
        <PaletteBody {...props} />
      </Show>
    </CommandSurface>
  );
}

function PaletteBody(props: PaletteProps) {
  const [query, setQuery] = createSignal("");
  const [active, setActive] = createSignal(0);
  const downloads = createDownloads(query, (text) => untrack(props.sources).findDownloads(text));
  const items = createMemo(() => results(query(), props.sources(), props.recent(), downloads()));
  const rows = createMemo(() => withHeadings(items()));
  const optionId = (index: number) => `palette-option-${index}`;
  createEffect(() => {
    const current = items()[active()];
    if (current === undefined || current.isDisabled === true) {
      setActive(Math.max(nextEnabled(items(), -1, 1), 0));
    }
  });
  const move = (step: 1 | -1) => {
    const next = nextEnabled(items(), active(), step);
    if (next >= 0) {
      setActive(next);
      document.getElementById(optionId(next))?.scrollIntoView({ block: "nearest" });
    }
  };
  const choose = (item: Item | undefined) => item !== undefined && item.isDisabled !== true && props.onChoose(item);
  const onKeyDown = (event: KeyboardEvent) => {
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : undefined;
    if (step !== undefined) {
      event.preventDefault();
      move(step);
    } else if (event.key === "Enter" && !isComposingKey(event)) {
      event.preventDefault();
      choose(items()[active()]);
    }
  };
  let input: HTMLInputElement | undefined;
  onMount(() => input?.focus());
  return (
    <div class="palette">
      <input
        ref={input}
        class="palette-input"
        role="combobox"
        aria-expanded={true}
        aria-controls="palette-list"
        aria-activedescendant={items().length > 0 ? optionId(active()) : undefined}
        aria-autocomplete="list"
        aria-label="Command palette"
        placeholder="Type a command or search downloads"
        spellcheck={false}
        autocomplete="off"
        value={query()}
        onInput={(event) => {
          setQuery(event.currentTarget.value);
          setActive(0);
        }}
        onKeyDown={onKeyDown}
      />
      <ul id="palette-list" class="palette-list" role="listbox" aria-label="Results" style={{ "--palette-rows": MAX_ROWS }}>
        <For each={rows()}>
          {(row, index) => (
            <>
              <Show when={row.heading}>{(heading) => <li class="palette-heading" role="presentation">{heading()}</li>}</Show>
              <li id={optionId(index())} class="palette-option" role="option" aria-selected={index() === active()} aria-disabled={row.item.isDisabled} onMouseMove={() => row.item.isDisabled !== true && setActive(index())} onClick={() => choose(row.item)}>
                <GroupIcon group={row.item.iconOf ?? row.item.group} />
                <span class="palette-label">{row.item.label}</span>
                <Show when={row.item.hint}>{(hint) => <kbd class="palette-hint">{hint()}</kbd>}</Show>
              </li>
            </>
          )}
        </For>
      </ul>
      <div class="palette-count" role="status">
        {countText(items())}
      </div>
    </div>
  );
}

function GroupIcon(props: { group: GroupName }) {
  return <Dynamic component={ICONS[props.group]} class="palette-icon" size={16} stroke-width={1.75} aria-hidden={true} />;
}
