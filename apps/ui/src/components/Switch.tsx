import { Switch as Primitive } from "@kobalte/core/switch";

export interface SwitchProps {
  /** The accessible name; the visible label sits beside the switch. */
  label: string;
  isOn: boolean;
  disabled?: boolean;
  /** Ids of what a screen reader reads after the name: a description, a problem. */
  describedBy?: string | undefined;
  isInvalid?: boolean;
  onChange: (isOn: boolean) => void;
}

/** A setting that is on or off and applies at once. */
export function Switch(props: SwitchProps) {
  return (
    <Primitive class="bw-switch" checked={props.isOn} disabled={props.disabled} onChange={props.onChange}>
      <Primitive.Input class="bw-switch-input" aria-label={props.label} aria-describedby={props.describedBy} aria-invalid={props.isInvalid === true ? true : undefined} />
      <Primitive.Control class="bw-switch-track">
        <Primitive.Thumb class="bw-switch-thumb" />
      </Primitive.Control>
    </Primitive>
  );
}
