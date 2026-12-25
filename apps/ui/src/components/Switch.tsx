import { Switch as Primitive } from "@kobalte/core/switch";

import { plain, type Words } from "../i18n";

export interface SwitchProps {
  /** Spoken as plain text. */
  label: Words;
  isOn: boolean;
  disabled?: boolean;
  describedBy?: string | undefined;
  isInvalid?: boolean;
  onChange: (isOn: boolean) => void;
}

export function Switch(props: SwitchProps) {
  return (
    <Primitive class="bw-switch" checked={props.isOn} disabled={props.disabled} onChange={props.onChange}>
      <Primitive.Input class="bw-switch-input" aria-label={plain(props.label)} aria-describedby={props.describedBy} aria-invalid={props.isInvalid === true ? true : undefined} />
      <Primitive.Control class="bw-switch-track">
        <Primitive.Thumb class="bw-switch-thumb" />
      </Primitive.Control>
    </Primitive>
  );
}
