// Only the rows in view are drawn, so a paste of 10,000 links draws a screenful.

import { For, Show } from "solid-js";

import { InlineAlert } from "../components";
import { message } from "../i18n";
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

export function EntryList(props: ListProps) {
  const list = createEntryWindow({ rows: props.form, selected: () => props.form.selected()?.input, select: props.form.select, onShown: props.form.showing });
  const { layout, view } = list;
  return (
    <>
      <div ref={view.attach} class="add-entries" role="list" aria-label={message("add-list-label")} onScroll={view.onScroll} onKeyDown={list.onKeyDown} onFocusIn={list.onFocusIn} onFocusOut={list.onFocusOut}>
        <div class="add-entries-space" style={{ height: `${layout.top(layout.count())}px` }}>
          <For each={[...list.drawn().keys()]}>{(input) => <Slot {...props} list={list} input={input} index={list.drawn().get(input) ?? 0} />}</For>
        </div>
      </div>
      <ProblemRows form={props.form} list={list} />
      <ClashAnnouncement form={props.form} names={props.names} />
    </>
  );
}

function Slot(props: ListProps & { list: EntryWindow; input: string; index: number }) {
  const place = () => ({ position: props.index + 1, size: props.form.count(), isSelected: props.list.isSelected(props.input), isTabStop: props.list.isTabStop(props.input), attach: (element: HTMLElement) => props.list.attach(element, props.input) });
  return (
    <div class="add-entry-slot" style={{ transform: `translateY(${props.list.layout.top(props.index)}px)` }}>
      <Show when={props.form.row(props.input)}>{(entry) => <EntryRow entry={entry()} form={props.form} sizeBase={props.sizeBase} names={props.names} place={place()} />}</Show>
    </div>
  );
}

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
      <InlineAlert severity="danger" action={{ label: message("add-show-next"), onClick: showNext }}>
        {count() === 1 ? message("add-row-needs-change-one") : message("add-row-needs-change-many", { count: count() })}
      </InlineAlert>
    </Show>
  );
}

/** Read aloud, never drawn: only the edited row's name line, once the engine has answered. */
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
