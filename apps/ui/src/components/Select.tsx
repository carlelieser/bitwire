import { Select as Primitive } from "@kobalte/core/select";
import { Check, ChevronDown } from "lucide-solid";
import { createSignal } from "solid-js";

import { isComposingKey } from "./composition";
import { closeUnderCover, useCover } from "./cover";

export interface SelectOption<Value extends string> {
  value: Value;
  label: string;
}

export interface SelectProps<Value extends string> {
  /** Links a field's `<label for>` to the trigger. */
  id?: string;
  label: string;
  value: Value;
  options: SelectOption<Value>[];
  disabled?: boolean;
  /** The id of the message that describes the select, a hint or a refusal. */
  describedBy?: string;
  /** The value is refused. */
  invalid?: boolean;
  /** The choices' labels are text another party wrote, so each is set in a direction run of its own. */
  isIsolated?: boolean;
  onChange: (value: Value) => void;
}

/** A key an input method is composing with must not jump to a choice by its letter. */
function ignoreComposing(event: KeyboardEvent): void {
  if (isComposingKey(event)) {
    event.stopPropagation();
  }
}

/** One of several choices in a list that opens below; type to jump to one. The list takes a value of "" for none chosen and shows its placeholder, so the placeholder is that choice's label. */
export function Select<Value extends string>(props: SelectProps<Value>) {
  const selected = () => props.options.find((option) => option.value === props.value) ?? { value: props.value, label: props.value };
  const shown = (label: string) => (props.isIsolated === true ? <bdi>{label}</bdi> : label);
  const cover = useCover();
  const [isOpen, setOpen] = createSignal(false);
  let trigger: HTMLButtonElement | undefined;
  closeUnderCover(isOpen, () => setOpen(false), () => trigger);
  return (
    <Primitive<SelectOption<Value>>
      open={isOpen() && !cover.isOn()}
      onOpenChange={setOpen}
      options={props.options}
      optionValue="value"
      optionTextValue="label"
      value={selected()}
      disabled={props.disabled}
      disallowEmptySelection
      placeholder={selected().label}
      onChange={(option) => option !== null && option.value !== props.value && props.onChange(option.value)}
      itemComponent={(item) => (
        <Primitive.Item item={item.item} class="bw-menu-item bw-select-item">
          <Primitive.ItemLabel title={item.item.rawValue.label}>{shown(item.item.rawValue.label)}</Primitive.ItemLabel>
          <Primitive.ItemIndicator class="bw-select-check">
            <Check size={14} stroke-width={1.75} aria-hidden={true} />
          </Primitive.ItemIndicator>
        </Primitive.Item>
      )}
    >
      <Primitive.Trigger ref={trigger} id={props.id} class="bw-button bw-select" aria-label={props.label} aria-describedby={props.describedBy} aria-invalid={props.invalid} on:keydown={ignoreComposing}>
        <Primitive.Value<SelectOption<Value>>>{(state) => shown(state.selectedOption()?.label ?? selected().label)}</Primitive.Value>
        <ChevronDown size={14} stroke-width={1.75} aria-hidden={true} />
      </Primitive.Trigger>
      <Primitive.Portal>
        <Primitive.Content class="bw-menu">
          <Primitive.Listbox class="bw-select-list" on:keydown={ignoreComposing} />
        </Primitive.Content>
      </Primitive.Portal>
    </Primitive>
  );
}
