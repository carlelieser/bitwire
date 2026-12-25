import { AlertDialog } from "@kobalte/core/alert-dialog";
import { batch, createEffect, createSignal, For, on, Show } from "solid-js";

import { Button } from "./Button";
import { Checkbox } from "./Checkbox";
import { InlineAlert } from "./InlineAlert";
import { AttributedTitle } from "./PluginSource";
import { rememberOpener } from "./sheetFocus";
import { ignoreTypedAhead } from "./typedAhead";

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
  /**
   * Confirming leaves the dialog open. When `onConfirm` returns a promise, the dialog waits for it: the confirm button keeps the focus, reads `busy`
   * and takes no second press, the safe button and `Esc` do nothing, and the dialog closes when the promise ends with no refusal, or shows the
   * refusal with the focus on the safe button. Without a promise, the caller closes the dialog.
   */
  isHeld?: boolean;
  /** What the confirm button reads while the engine is asked: its verb with "…", as "Removing…". */
  busy?: string;
  /** The refusal comes first, above the body, where the person is already reading. */
  isProblemAtTop?: boolean;
  /**
   * Closing gives the focus back to `opener`, or to what had it when the dialog opened, for a question raised from a field and not from a button.
   * Temporary: issue #291 replaces it with one guard in `rememberOpener`.
   */
  isFocusReturned?: boolean;
  opener?: () => HTMLElement | null | undefined;
  onClose: () => void;
  /** The ids of the checked options, when confirmed. A held dialog's work answers `undefined` when done, or why it was not. */
  onConfirm: (checked: ReadonlySet<string>) => void | Promise<string | undefined>;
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
  const [isBusy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<string>();
  ignoreTypedAhead();
  // The refusal is read where the person is: on the safe button, never on the page behind.
  createEffect(on(problem, (text) => text !== undefined && content?.querySelector<HTMLButtonElement>(".bw-confirm-buttons button")?.focus(), { defer: true }));
  const close = () => !isBusy() && props.onClose();
  const hold = async (work: Promise<string | undefined>) => {
    setProblem(undefined);
    setBusy(true);
    const refusal = await work;
    batch(() => {
      setBusy(false);
      setProblem(refusal);
    });
    if (refusal === undefined) {
      props.onClose();
    }
  };
  const confirm = () => {
    if (props.isHeld !== true) {
      props.onClose();
    }
    const work = props.onConfirm(options.checked());
    if (props.isHeld === true && work !== undefined) {
      void hold(work);
    }
  };
  return (
    <AlertDialog open={true} onOpenChange={(isOpen) => !isOpen && close()} modal>
      <AlertDialog.Portal>
        <AlertDialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-sheet-position bw-confirm-position">
          <AlertDialog.Content ref={content} class="bw-sheet bw-confirm" onOpenAutoFocus={focusSafeButton} onCloseAutoFocus={giveFocusBack}>
            <AlertDialog.Title class="bw-confirm-title">
              <AttributedTitle fromPlugin={props.fromPlugin}>{props.title}</AttributedTitle>
            </AlertDialog.Title>
            <Show when={props.isProblemAtTop === true && problem()}>{(text) => <InlineAlert severity="danger">{text()}</InlineAlert>}</Show>
            <AlertDialog.Description class="bw-confirm-body">{props.body}</AlertDialog.Description>
            <Show when={props.warning}>{(text) => <InlineAlert severity="warning">{text()}</InlineAlert>}</Show>
            <Show when={props.checks}>{(checks) => <Options checks={checks()} options={options} />}</Show>
            <Show when={props.isProblemAtTop !== true && problem()}>{(text) => <InlineAlert severity="danger">{text()}</InlineAlert>}</Show>
            <div class="bw-confirm-buttons">
              <Button disabled={isBusy()} onClick={close}>
                {props.keep}
              </Button>
              <Button variant={props.confirmVariant ?? "destructive"} disabled={props.isConfirmOff === true || isMissing()} isBusy={isBusy()} onClick={confirm}>
                {isBusy() ? (props.busy ?? props.confirm) : props.confirm}
              </Button>
            </div>
          </AlertDialog.Content>
        </div>
      </AlertDialog.Portal>
    </AlertDialog>
  );
}
