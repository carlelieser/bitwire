// Names are plain; values are secrets and masked (FEATURES §5 "Advanced").

import { Plus, X } from "lucide-solid";
import { createUniqueId, Index, Show } from "solid-js";

import { FieldMessage } from "../components";
import { addRow, editRow, type FocusTarget, focusAfterAdd, focusAfterRemove, removeRow } from "./headerRows";
import type { HeaderRow } from "./model";
import type { FieldRefusal, HeaderPart } from "./refusal";
import { SecretInput } from "./SecretInput";
import { message } from "../i18n";

export interface HeaderListProps {
  rows: readonly HeaderRow[];
  /** The engine's refusal of the list or of one of its rows, in the window's words. */
  refusal?: FieldRefusal | undefined;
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
  const ofRow = (index: number) => (props.refusal?.header?.row === index ? props.refusal : undefined);
  const ofList = () => (props.refusal?.header === undefined ? props.refusal : undefined);
  return (
    <div class="request-headers" ref={root} role="group" aria-label={message("request-header-list-label")} aria-describedby={ofList() === undefined ? undefined : `${id}-message`}>
      <Index each={props.rows}>
        {(row, index) => (
          <HeaderRowFields
            row={row()}
            index={index}
            id={`${id}-row-${index}`}
            refused={ofRow(index)}
            isListRefused={ofList() !== undefined}
            onChange={(change) => props.onChange(editRow(props.rows, index, change))}
            onRemove={() => remove(index)}
          />
        )}
      </Index>
      <div class="request-add">
        <button type="button" class="bw-button" data-add onClick={add}>
          <Plus size={14} stroke-width={1.75} aria-hidden={true} /> {message("request-add-header")}
        </button>
      </div>
      <Show when={ofList()}>{(refusal) => <FieldMessage id={`${id}-message`} severity="danger" text={refusal().text} />}</Show>
    </div>
  );
}

interface HeaderRowProps {
  row: HeaderRow;
  index: number;
  id: string;
  refused: FieldRefusal | undefined;
  isListRefused: boolean;
  onChange: (change: Partial<HeaderRow>) => void;
  onRemove: () => void;
}

/** A refusal that names no part concerns both. */
function concerns(refused: FieldRefusal | undefined, part: HeaderPart): boolean {
  return refused !== undefined && (refused.header?.part === undefined || refused.header.part === part);
}

function HeaderRowFields(props: HeaderRowProps) {
  const number = props.index + 1;
  const isInvalid = (part: HeaderPart) => props.isListRefused || concerns(props.refused, part);
  const describedBy = (part: HeaderPart) => (concerns(props.refused, part) ? `${props.id}-message` : undefined);
  return (
    <div class="request-header">
      <div class="request-header-row">
        <input
          class="bw-input request-mono"
          data-name={props.index}
          spellcheck={false}
          autocomplete="off"
          aria-label={message("request-header-name", { number })}
          aria-invalid={isInvalid("name")}
          aria-describedby={describedBy("name")}
          placeholder={message("request-name-placeholder")}
          value={props.row.name}
          onInput={(event) => props.onChange({ name: event.currentTarget.value })}
        />
        <SecretInput label={message("request-header-value", { number })} placeholder={message("request-value-placeholder")} value={props.row.value} isInvalid={isInvalid("value")} describedBy={describedBy("value")} onInput={(value) => props.onChange({ value })} />
        <button type="button" class="bw-icon-button" aria-label={message("request-remove-header", { number })} onClick={() => props.onRemove()}>
          <X size={14} stroke-width={1.75} aria-hidden={true} />
        </button>
      </div>
      <Show when={props.refused}>{(refusal) => <FieldMessage id={`${props.id}-message`} severity="danger" text={refusal().text} />}</Show>
    </div>
  );
}
