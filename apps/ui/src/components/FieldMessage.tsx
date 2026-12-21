export interface FieldMessageProps {
  /** Referenced by the field's `aria-describedby`. */
  id: string;
  severity: "info" | "warning" | "danger";
  text: string;
}

export function FieldMessage(props: FieldMessageProps) {
  return (
    <p id={props.id} class="bw-field-message" data-severity={props.severity}>
      {props.text}
    </p>
  );
}
