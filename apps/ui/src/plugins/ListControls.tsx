// Removing a row focuses the row that took its place, else the one before,
// else **Add**, so focus is never lost.

import { Plus, X } from "lucide-solid";
import { Index, Show } from "solid-js";

import { PluginText } from "../components";
import { message } from "../i18n";
import { focusAfterAdd, focusAfterRemove, type FocusTarget } from "../request/headerRows";
import type { ControlProps } from "./PluginField";
import type { MapRows } from "./schema";
import { TEXT_BOUNDS } from "./text";

function maxItems(props: ControlProps): number {
  return props.field.type === "list" || props.field.type === "map" ? props.field.maxItems : 0;
}

function focusIn(root: HTMLElement | undefined, target: FocusTarget): void {
  queueMicrotask(() => root?.querySelector<HTMLElement>(target.kind === "add" ? "[data-add]" : `[data-row="${target.index}"]`)?.focus());
}

function RowsFrame(props: ControlProps & { count: number; onAdd: () => void; ref: (root: HTMLDivElement) => void; children: unknown }) {
  return (
    <div class="plugin-rows" role="group" aria-label={props.field.label} aria-describedby={props.describedBy} ref={props.ref}>
      <span class="plugin-group-label" aria-hidden={true}>
        <PluginText text={props.field.label} />
      </span>
      {props.children as never}
      <Show when={props.count < maxItems(props)}>
        <button type="button" class="bw-button plugin-add" data-variant="secondary" data-add aria-label={message("plugins-add-to", { label: props.field.label })} disabled={props.isDisabled} onClick={() => props.onAdd()}>
          <Plus size={14} stroke-width={1.75} aria-hidden={true} />
          {message("plugins-add")}
        </button>
      </Show>
    </div>
  );
}

function RemoveButton(props: { label: string; isDisabled: boolean; onRemove: () => void }) {
  return (
    <button type="button" class="bw-icon-button" aria-label={props.label} disabled={props.isDisabled} onClick={() => props.onRemove()}>
      <X size={14} stroke-width={1.75} aria-hidden={true} />
    </button>
  );
}

export function ListControl(props: ControlProps) {
  let root: HTMLDivElement | undefined;
  const items = () => (Array.isArray(props.value) ? (props.value as string[]) : []);
  const add = () => {
    const next = [...items(), ""];
    props.onChange(next);
    focusIn(root, focusAfterAdd(next.length));
  };
  const remove = (index: number) => {
    const next = items().filter((_, position) => position !== index);
    props.onChange(next);
    focusIn(root, focusAfterRemove(next.length, index));
  };
  const edit = (index: number, text: string) => props.onChange(items().map((item, position) => (position === index ? text : item)));
  return (
    <RowsFrame {...props} count={items().length} onAdd={add} ref={(element) => (root = element)}>
      <Index each={items()}>
        {(item, index) => (
          <div class="plugin-row">
            <input class="bw-input" data-row={index} spellcheck={false} maxLength={TEXT_BOUNDS.input} placeholder={props.field.placeholder} aria-label={message("plugins-field-index", { label: props.field.label, index: index + 1 })} disabled={props.isDisabled} value={item()} onInput={(event) => edit(index, event.currentTarget.value)} />
            <RemoveButton label={message("plugins-remove-index", { label: props.field.label, index: index + 1 })} isDisabled={props.isDisabled} onRemove={() => remove(index)} />
          </div>
        )}
      </Index>
    </RowsFrame>
  );
}

export function MapControl(props: ControlProps) {
  let root: HTMLDivElement | undefined;
  const rows = (): MapRows => (Array.isArray(props.value) ? (props.value as MapRows) : []);
  const add = () => {
    const next: MapRows = [...rows(), ["", ""]];
    props.onChange(next);
    focusIn(root, focusAfterAdd(next.length));
  };
  const remove = (index: number) => {
    const next = rows().filter((_, position) => position !== index);
    props.onChange(next);
    focusIn(root, focusAfterRemove(next.length, index));
  };
  const edit = (index: number, part: 0 | 1, text: string) => {
    const changed = (row: MapRows[number]): MapRows[number] => (part === 0 ? [text, row[1]] : [row[0], text]);
    props.onChange(rows().map((row, position) => (position === index ? changed(row) : row)));
  };
  return (
    <RowsFrame {...props} count={rows().length} onAdd={add} ref={(element) => (root = element)}>
      <Index each={rows()}>
        {(row, index) => (
          <div class="plugin-row">
            <input class="bw-input" data-row={index} spellcheck={false} maxLength={TEXT_BOUNDS.input} aria-label={message("plugins-field-index-key", { label: props.field.label, index: index + 1 })} disabled={props.isDisabled} value={row()[0]} onInput={(event) => edit(index, 0, event.currentTarget.value)} />
            <input class="bw-input" spellcheck={false} maxLength={TEXT_BOUNDS.input} aria-label={message("plugins-field-index-value", { label: props.field.label, index: index + 1 })} disabled={props.isDisabled} value={row()[1]} onInput={(event) => edit(index, 1, event.currentTarget.value)} />
            <RemoveButton label={message("plugins-remove-index", { label: props.field.label, index: index + 1 })} isDisabled={props.isDisabled} onRemove={() => remove(index)} />
          </div>
        )}
      </Index>
    </RowsFrame>
  );
}
