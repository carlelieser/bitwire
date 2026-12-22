// The custom headers' key/value list (FEATURES §5 "Advanced"). Names are
// plain; values are secrets and masked.

import { Plus, X } from "lucide-solid";
import { createUniqueId, Index, Show } from "solid-js";

import { FieldMessage } from "../components";
import { addRow, editRow, type FocusTarget, focusAfterAdd, focusAfterRemove, removeRow } from "./headerRows";
import type { HeaderRow } from "./model";
import { SecretInput } from "./SecretInput";

export interface HeaderListProps {
  rows: readonly HeaderRow[];
  /** The engine's refusal of the list, as sent. */
  refusal?: string | undefined;
  onChange: (rows: HeaderRow[]) => void;
}

export function HeaderList(props: HeaderListProps) {
  const id = createUniqueId();
  let root: HTMLDivElement | undefined;
  const focus = (target: FocusTarget) =>
    queueMicrotask(() => root?.querySelector<HTMLElement>(target.kind === "add" ? "[data-add]" : `[data-name="${target.index}"]`)?.focus());
  const add = () => {
    const next = addRow(props.rows);
    props.onChange(next);
    focus(focusAfterAdd(next.length));
  };
  const remove = (index: number) => {
    const next = removeRow(props.rows, index);
    props.onChange(next);
    focus(focusAfterRemove(next.length, index));
  };
  return (
    <div class="request-headers" ref={root} role="group" aria-label="Headers" aria-describedby={props.refusal === undefined ? undefined : `${id}-message`}>
      <Index each={props.rows}>
        {(row, index) => <HeaderRowFields row={row()} index={index} isRefused={props.refusal !== undefined} onChange={(change) => props.onChange(editRow(props.rows, index, change))} onRemove={() => remove(index)} />}
      </Index>
      <div class="request-add">
        <button type="button" class="bw-button" data-add onClick={add}>
          <Plus size={14} stroke-width={1.75} aria-hidden={true} /> Add header
        </button>
      </div>
      <Show when={props.refusal}>{(text) => <FieldMessage id={`${id}-message`} severity="danger" text={text()} />}</Show>
    </div>
  );
}

interface HeaderRowProps {
  row: HeaderRow;
  index: number;
  isRefused: boolean;
  onChange: (change: Partial<HeaderRow>) => void;
  onRemove: () => void;
}

function HeaderRowFields(props: HeaderRowProps) {
  const number = props.index + 1;
  return (
    <div class="request-header-row">
      <input
        class="bw-input request-mono"
        data-name={props.index}
        spellcheck={false}
        autocomplete="off"
        aria-label={`Header ${number} name`}
        aria-invalid={props.isRefused}
        placeholder="Name"
        value={props.row.name}
        onInput={(event) => props.onChange({ name: event.currentTarget.value })}
      />
      <SecretInput label={`Header ${number} value`} placeholder="Value" value={props.row.value} isInvalid={props.isRefused} onInput={(value) => props.onChange({ value })} />
      <button type="button" class="bw-icon-button" aria-label={`Remove header ${number}`} onClick={() => props.onRemove()}>
        <X size={14} stroke-width={1.75} aria-hidden={true} />
      </button>
    </div>
  );
}
