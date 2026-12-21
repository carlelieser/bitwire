import { AlertDialog } from "@kobalte/core/alert-dialog";
import { createSignal, For, Show } from "solid-js";

import { Button } from "./Button";
import { Checkbox } from "./Checkbox";

/** An option the person sets before confirming. */
export interface ConfirmCheck {
  id: string;
  label: string;
  /** Checked when the dialog opens. */
  isOn: boolean;
}

export interface ConfirmDialogProps {
  title: string;
  body: string;
  /** The button that changes nothing. */
  keep: string;
  confirm: string;
  checks?: ConfirmCheck[];
  onClose: () => void;
  /** The ids of the checked options, when confirmed. */
  onConfirm: (checked: ReadonlySet<string>) => void;
}

/** Which options are checked, starting from their defaults. */
function createChecked(checks: readonly ConfirmCheck[]) {
  const [checked, setChecked] = createSignal<ReadonlySet<string>>(new Set(checks.filter((check) => check.isOn).map((check) => check.id)));
  const toggle = (id: string, isOn: boolean) => {
    const next = new Set(checked());
    if (isOn) {
      next.add(id);
    } else {
      next.delete(id);
    }
    setChecked(next);
  };
  return { checked, toggle };
}

function Options(props: { checks: readonly ConfirmCheck[]; options: ReturnType<typeof createChecked> }) {
  return (
    <div class="bw-confirm-checks">
      <For each={props.checks}>
        {(check) => <Checkbox label={check.label} isChecked={props.options.checked().has(check.id)} onChange={(isOn) => props.options.toggle(check.id, isOn)} />}
      </For>
    </div>
  );
}

/** A modal question; the safe button has the focus, so Enter and Esc both keep things as they are. */
export function ConfirmDialog(props: ConfirmDialogProps) {
  let content: HTMLDivElement | undefined;
  const focusSafeButton = (event: Event) => {
    event.preventDefault();
    content?.querySelector<HTMLButtonElement>(".bw-confirm-buttons button")?.focus();
  };
  const options = createChecked(props.checks ?? []);
  const confirm = () => {
    props.onClose();
    props.onConfirm(options.checked());
  };
  return (
    <AlertDialog open={true} onOpenChange={(isOpen) => !isOpen && props.onClose()} modal>
      <AlertDialog.Portal>
        <AlertDialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-sheet-position bw-confirm-position">
          <AlertDialog.Content ref={content} class="bw-sheet bw-confirm" onOpenAutoFocus={focusSafeButton}>
            <AlertDialog.Title class="bw-confirm-title">{props.title}</AlertDialog.Title>
            <AlertDialog.Description class="bw-confirm-body">{props.body}</AlertDialog.Description>
            <Show when={props.checks}>{(checks) => <Options checks={checks()} options={options} />}</Show>
            <div class="bw-confirm-buttons">
              <Button onClick={() => props.onClose()}>{props.keep}</Button>
              <Button variant="destructive" onClick={confirm}>
                {props.confirm}
              </Button>
            </div>
          </AlertDialog.Content>
        </div>
      </AlertDialog.Portal>
    </AlertDialog>
  );
}
