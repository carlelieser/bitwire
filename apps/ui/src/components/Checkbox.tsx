import { Checkbox as Primitive } from "@kobalte/core/checkbox";
import { Check } from "lucide-solid";

export interface CheckboxProps {
  label: string;
  isChecked: boolean;
  disabled?: boolean;
  /** The id of the message that goes with the choice. */
  describedBy?: string;
  onChange: (isChecked: boolean) => void;
}

/** A yes-or-no choice made before something happens, labelled beside the box. */
export function Checkbox(props: CheckboxProps) {
  return (
    <Primitive class="bw-checkbox" checked={props.isChecked} disabled={props.disabled} onChange={props.onChange}>
      <Primitive.Input class="bw-checkbox-input" aria-describedby={props.describedBy} />
      <Primitive.Control class="bw-checkbox-box">
        <Primitive.Indicator>
          <Check size={12} stroke-width={2.5} aria-hidden={true} />
        </Primitive.Indicator>
      </Primitive.Control>
      <Primitive.Label class="bw-checkbox-label">{props.label}</Primitive.Label>
    </Primitive>
  );
}
