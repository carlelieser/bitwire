import { ArrowRight, CircleCheck, Download, History, Plus, Puzzle, Zap } from "lucide-solid";
import { createEffect, createMemo, createSignal, For, onCleanup, onMount, Show, untrack } from "solid-js";
import { Dynamic } from "solid-js/web";

import { CommandSurface, Prose } from "../components";
import { message } from "../i18n";
import { isComposingKey } from "../components/composition";
import { createDownloads } from "./downloads";
import { fitList } from "./fit";
import { createHighlight } from "./highlight";
import { type GroupName, type Item, results, type Sources } from "./model";
import "./palette.css";

export interface PaletteProps {
  isOpen: boolean;
  onClose: () => void;
  sources: () => Sources;
  recent: () => readonly string[];
  onChoose: (item: Item) => void;
}

interface Row {
  item: Item;
  heading?: GroupName;
}

const ICONS: Record<GroupName, typeof Zap> = { top: Plus, recent: History, selection: CircleCheck, downloads: Download, "go-to": ArrowRight, commands: Zap, "plugin-actions": Puzzle };

const GROUP_LABEL_IDS: Record<Exclude<GroupName, "top">, string> = { recent: "palette-group-recent", selection: "palette-group-selection", downloads: "palette-group-downloads", "go-to": "palette-group-go-to", commands: "palette-group-commands", "plugin-actions": "palette-group-plugin-actions" };

function withHeadings(items: readonly Item[]): Row[] {
  return items.map((item, index) => ({ item, heading: item.group !== "top" && item.group !== items[index - 1]?.group ? item.group : undefined }));
}

/** The fallback row is the offer of a search, not a result of one. */
function countText(items: readonly Item[]): string {
  const count = items.filter((item) => item.isDisabled !== true).length;
  return items.every((item) => item.isFallback || item.isDisabled) ? message("palette-no-matches") : count === 1 ? message("palette-count-one") : message("palette-count-many", { count });
}

export function Palette(props: PaletteProps) {
  return (
    <CommandSurface label={message("palette-label")} isOpen={props.isOpen} onClose={props.onClose}>
      <Show when={props.isOpen}>
        <PaletteBody {...props} />
      </Show>
    </CommandSurface>
  );
}

function PaletteBody(props: PaletteProps) {
  const [query, setQuery] = createSignal("");
  const isAway = createMemo(() => props.sources().downloadsAway !== undefined);
  const downloads = createDownloads(query, (text) => untrack(props.sources).findDownloads(text), isAway);
  const items = createMemo(() => results(query(), props.sources(), props.recent(), downloads()));
  const rows = createMemo(() => withHeadings(items()));
  const highlight = createHighlight(items);
  const optionId = (index: number) => `palette-option-${index}`;
  const move = (step: 1 | -1) => {
    highlight.step(step);
    document.getElementById(optionId(highlight.index()))?.scrollIntoView({ block: "nearest" });
  };
  const choose = (item: Item | undefined) => item !== undefined && item.isDisabled !== true && props.onChoose(item);
  const onKeyDown = (event: KeyboardEvent) => {
    const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : undefined;
    if (step !== undefined) {
      event.preventDefault();
      move(step);
    } else if (event.key === "Enter" && !isComposingKey(event)) {
      event.preventDefault();
      choose(highlight.chosen());
    }
  };
  let input: HTMLInputElement | undefined;
  let root: HTMLDivElement | undefined;
  let list: HTMLUListElement | undefined;
  const [listHeight, setListHeight] = createSignal<number>();
  const refit = () => {
    if (list === undefined || root === undefined) return;
    setListHeight(fitList(list, root));
  };
  createEffect(() => {
    rows();
    refit();
  });
  window.addEventListener("resize", refit);
  onCleanup(() => window.removeEventListener("resize", refit));
  onMount(() => input?.focus());
  return (
    <div class="palette" ref={root}>
      <input
        ref={input}
        class="palette-input"
        role="combobox"
        aria-expanded={true}
        aria-controls="palette-list"
        aria-activedescendant={highlight.index() >= 0 ? optionId(highlight.index()) : undefined}
        aria-autocomplete="list"
        aria-label={message("palette-label")}
        placeholder={message("palette-placeholder")}
        spellcheck={false}
        autocomplete="off"
        value={query()}
        onInput={(event) => {
          setQuery(event.currentTarget.value);
          highlight.reset();
        }}
        onKeyDown={onKeyDown}
      />
      <ul ref={list} id="palette-list" class="palette-list" role="listbox" aria-label={message("palette-results-label")} style={{ "max-height": listHeight() === undefined ? undefined : `${listHeight()}px` }}>
        <For each={rows()}>
          {(row, index) => (
            <>
              <Show when={row.heading}>{(heading) => <li class="palette-heading" role="presentation">{message(GROUP_LABEL_IDS[heading() as Exclude<GroupName, "top">])}</li>}</Show>
              <li id={optionId(index())} class="palette-option" role="option" aria-selected={index() === highlight.index()} aria-disabled={row.item.isDisabled} onMouseMove={() => row.item.isDisabled !== true && highlight.point(row.item)} onClick={() => choose(row.item)}>
                <GroupIcon group={row.item.iconOf ?? row.item.group} />
                <span class="palette-label"><Prose text={row.item.words ?? row.item.label} /></span>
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
