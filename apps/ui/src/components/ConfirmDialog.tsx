import { AlertDialog } from "@kobalte/core/alert-dialog";
import { createSignal, For, Show } from "solid-js";

import { Button } from "./Button";
import { Checkbox } from "./Checkbox";
import { InlineAlert } from "./InlineAlert";
import { AttributedTitle } from "./PluginSource";
import { rememberOpener } from "./sheetFocus";

/** An option the person sets before confirming. */
export interface ConfirmCheck {
  id: string;
  label: string;
  /** Checked when the dialog opens. */
  isOn: boolean;
}

export interface ConfirmDialogProps {
  title: string;
  /** The plugin whose question this is: its "From {plugin}" line starts the title (PLUGINS §7.5). */
  fromPlugin?: string | undefined;
  body: string;
  /** The button that changes nothing. */
  keep: string;
  confirm: string;
  /** `destructive` unless given; `primary` for a confirm that grants or opens rather than removes (DESIGN §4.1). */
  confirmVariant?: "primary" | "destructive";
  checks?: ConfirmCheck[];
  /** The id of a check the confirm button needs on, as "I understand…" before a high-risk grant. */
  requires?: string;
  /** A warning shown above the checks. */
  warning?: string | undefined;
  /** The confirm button is off, as when what it would do cannot be done yet. */
  isConfirmOff?: boolean;
  /** Confirming leaves the dialog open, for the caller to close once its work is done; the confirm button is off while `isBusy`. */
  isHeld?: boolean;
  isBusy?: boolean;
  /** Why the confirmed work was not done, shown in the dialog as an alert. */
  problem?: string | undefined;
  /** The alert comes first, above the body, where the person is already reading. */
  isProblemAtTop?: boolean;
  /** The safe button is off, as while confirmed work that closing would not stop is under way. */
  isKeepOff?: boolean;
  /**
   * Closing gives the focus back to `opener`, or to what had it when the dialog opened, for a question raised from a field and not from a button.
   * Temporary: issue #291 replaces it with one guard in `rememberOpener`.
   */
  isFocusReturned?: boolean;
  opener?: () => HTMLElement | null | undefined;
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
  const returnFocus = rememberOpener();
  const giveFocusBack = () => {
    if (props.isFocusReturned !== true) {
      return;
    }
    const target = props.opener?.();
    if (target) {
      target.focus();
    } else {
      returnFocus();
    }
  };
  const options = createChecked(props.checks ?? []);
  const isMissing = () => props.requires !== undefined && !options.checked().has(props.requires);
  const confirm = () => {
    if (props.isHeld !== true) {
      props.onClose();
    }
    props.onConfirm(options.checked());
  };
  return (
    <AlertDialog open={true} onOpenChange={(isOpen) => !isOpen && props.onClose()} modal>
      <AlertDialog.Portal>
        <AlertDialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-sheet-position bw-confirm-position">
          <AlertDialog.Content ref={content} class="bw-sheet bw-confirm" onOpenAutoFocus={focusSafeButton} onCloseAutoFocus={giveFocusBack}>
            <AlertDialog.Title class="bw-confirm-title">
              <AttributedTitle fromPlugin={props.fromPlugin}>{props.title}</AttributedTitle>
            </AlertDialog.Title>
            <Show when={props.isProblemAtTop === true && props.problem}>{(text) => <InlineAlert severity="danger">{text()}</InlineAlert>}</Show>
            <AlertDialog.Description class="bw-confirm-body">{props.body}</AlertDialog.Description>
            <Show when={props.warning}>{(text) => <InlineAlert severity="warning">{text()}</InlineAlert>}</Show>
            <Show when={props.checks}>{(checks) => <Options checks={checks()} options={options} />}</Show>
            <Show when={props.isProblemAtTop !== true && props.problem}>{(text) => <InlineAlert severity="danger">{text()}</InlineAlert>}</Show>
            <div class="bw-confirm-buttons">
              <Button disabled={props.isKeepOff === true} onClick={() => props.onClose()}>
                {props.keep}
              </Button>
              <Button variant={props.confirmVariant ?? "destructive"} disabled={props.isConfirmOff === true || props.isBusy === true || isMissing()} onClick={confirm}>
                {props.confirm}
              </Button>
            </div>
          </AlertDialog.Content>
        </div>
      </AlertDialog.Portal>
    </AlertDialog>
  );
}
