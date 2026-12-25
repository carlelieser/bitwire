import { SegmentedControl as Primitive } from "@kobalte/core/segmented-control";
import { For } from "solid-js";

export interface SegmentedControlProps<Value extends string> {
  label: string;
  value: Value;
  options: readonly { value: Value; label: string }[];
  onChange: (value: Value) => void;
  /** No choice can be made, as for a value the managed policy fixes. */
  disabled?: boolean;
  /** Ids of what a screen reader reads after the name: a hint, a problem. */
  describedBy?: string | undefined;
  /** The choices' tab index; unset, Tab reaches the chosen one as for any radio group. */
  tabIndex?: number;
}

/** One of a few choices, all visible; arrow keys move between them. */
export function SegmentedControl<Value extends string>(props: SegmentedControlProps<Value>) {
  return (
    <Primitive class="bw-segmented" aria-label={props.label} aria-describedby={props.describedBy} disabled={props.disabled} value={props.value} onChange={(value) => props.onChange(value as Value)}>
      <For each={props.options}>
        {(option) => (
          <Primitive.Item class="bw-segment" value={option.value}>
            <Primitive.ItemInput class="bw-segment-input" tabIndex={props.tabIndex} />
            <Primitive.ItemLabel class="bw-segment-label">{option.label}</Primitive.ItemLabel>
          </Primitive.Item>
        )}
      </For>
    </Primitive>
  );
}
