import { Eye, EyeOff } from "lucide-solid";
import { createSignal } from "solid-js";

export interface SecretInputProps {
  id?: string;
  label: string;
  value: string;
  isInvalid: boolean;
  describedBy?: string | undefined;
  placeholder?: string;
  /** What the browser may fill in: nothing, or `new-password` so a password is not offered for saving. */
  autocomplete?: "off" | "new-password";
  /** The field a sheet focuses when it opens. */
  isAutofocus?: boolean;
  onInput: (text: string) => void;
}

/** A field holding a secret: masked until shown, never filled in by the browser. */
export function SecretInput(props: SecretInputProps) {
  const [isShown, setShown] = createSignal(false);
  return (
    <div class="request-secret">
      <input
        id={props.id}
        class="bw-input request-mono"
        type={isShown() ? "text" : "password"}
        autocomplete={props.autocomplete ?? "off"}
        autofocus={props.isAutofocus === true}
        spellcheck={false}
        aria-label={props.id === undefined ? props.label : undefined}
        aria-invalid={props.isInvalid}
        aria-describedby={props.describedBy}
        placeholder={props.placeholder}
        value={props.value}
        onInput={(event) => props.onInput(event.currentTarget.value)}
      />
      <button type="button" class="bw-icon-button" aria-label={`${isShown() ? "Hide" : "Show"} ${props.label.toLowerCase()}`} aria-pressed={isShown()} onClick={() => setShown(!isShown())}>
        {isShown() ? <EyeOff size={14} stroke-width={1.75} aria-hidden={true} /> : <Eye size={14} stroke-width={1.75} aria-hidden={true} />}
      </button>
    </div>
  );
}
