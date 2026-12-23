// The add dialog's list of rows (FEATURES §5 "Add dialog"): only the rows in
// view are drawn, so a paste of 10,000 links draws a screenful.

import { For, Show } from "solid-js";

import { InlineAlert } from "../components";
import type { SizeBase } from "../jobs/format";
import { EntryRow } from "./EntryRow";
import { createEntryWindow, type EntryWindow } from "./entryWindow";
import type { AddForm } from "./form";
import { displayName } from "./model";
import { type NameState, previewOf } from "./namePreview";
import { clashLine } from "./nameClash";

interface ListProps {
  form: AddForm;
  sizeBase: SizeBase;
  names?: (() => NameState) | undefined;
}

/** One row per entry: checkbox, name, size, type, status; the arrow keys, Home, End, and the page keys move between rows. */
export function EntryList(props: ListProps) {
  const list = createEntryWindow({ rows: props.form, selected: () => props.form.selected()?.input, select: props.form.select, onShown: props.form.showing });
  const { layout, view } = list;
  return (
    <>
      <div ref={view.attach} class="add-entries" role="list" aria-label="Downloads to add" onScroll={view.onScroll} onKeyDown={list.onKeyDown} onFocusIn={list.onFocusIn} onFocusOut={list.onFocusOut}>
        <div class="add-entries-space" style={{ height: `${layout.top(layout.count())}px` }}>
          <For each={[...list.drawn().keys()]}>{(input) => <Slot {...props} list={list} input={input} index={list.drawn().get(input) ?? 0} />}</For>
        </div>
      </div>
      <ProblemRows form={props.form} list={list} />
      <ClashAnnouncement form={props.form} names={props.names} />
    </>
  );
}

/** One drawn row, at `index` in the whole list. */
function Slot(props: ListProps & { list: EntryWindow; input: string; index: number }) {
  const place = () => ({ position: props.index + 1, size: props.form.count(), isSelected: props.list.isSelected(props.input), isTabStop: props.list.isTabStop(props.input), attach: (element: HTMLElement) => props.list.attach(element, props.input) });
  return (
    <div class="add-entry-slot" style={{ transform: `translateY(${props.list.layout.top(props.index)}px)` }}>
      <Show when={props.form.row(props.input)}>{(entry) => <EntryRow entry={entry()} form={props.form} sizeBase={props.sizeBase} names={props.names} place={place()} />}</Show>
    </div>
  );
}

/** How many rows keep Download disabled, and a way to the next of them wherever it is in the list. */
function ProblemRows(props: { form: AddForm; list: EntryWindow }) {
  const count = () => props.form.tally.amount("blocked");
  const showNext = () => {
    const next = props.form.nextBlocked(props.form.selected()?.input);
    if (next !== undefined) {
      props.list.moveTo(next);
    }
  };
  return (
    <Show when={count() > 0}>
      <InlineAlert severity="danger" action={{ label: "Show next", onClick: showNext }}>
        {count() === 1 ? "1 row needs a change before Download." : `${count()} rows need a change before Download.`}
      </InlineAlert>
    </Show>
  );
}

/** Read aloud, never drawn: the name line of the row being edited, once the engine has answered for it; the other rows' lines stay quiet. */
function ClashAnnouncement(props: { form: AddForm; names: (() => NameState) | undefined }) {
  const text = () => {
    const entry = props.form.selected();
    if (entry === undefined || props.names === undefined) {
      return "";
    }
    const line = clashLine(previewOf(props.names(), entry.input));
    return line === undefined ? "" : `${displayName(entry)}: ${line.text}`;
  };
  return (
    <div class="add-clash-announcement" role="status" aria-live="polite">
      {text()}
    </div>
  );
}
