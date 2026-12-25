import { AlertDialog } from "@kobalte/core/alert-dialog";
import { batch, createEffect, createSignal, For, on, Show } from "solid-js";

import { isUnknownProblem, type Problem, problemText } from "../engine/errors";
import type { Words } from "../i18n";
import { Button } from "./Button";
import { Checkbox } from "./Checkbox";
import { InlineAlert } from "./InlineAlert";
import { Prose } from "./Prose";
import { AttributedTitle } from "./PluginSource";
import { useCover } from "./cover";
import { rememberOpener } from "./sheetFocus";
import { ignoreTypedAhead } from "./typedAhead";

export interface ConfirmCheck {
  id: string;
  label: Words;
  isOn: boolean;
}

export interface ConfirmDialogProps {
  title: Words;
  /** The plugin whose question this is: its "From {plugin}" line starts the title (PLUGINS §7.5). */
  fromPlugin?: string | undefined;
  body: Words;
  keep: string;
  confirm: string;
  /** `destructive` unless given; `primary` for a confirm that grants or opens rather than removes (DESIGN §4.1). */
  confirmVariant?: "primary" | "destructive";
  checks?: ConfirmCheck[];
  /** The id of a check the confirm button needs on, as "I understand…" before a high-risk grant. */
  requires?: string;
  warning?: Words | undefined;
  isConfirmOff?: boolean;
  /** Confirming waits for the promise `onConfirm` returns, then closes unless it was refused; without a promise the caller closes the dialog. */
  isHeld?: boolean;
  /** The confirm button's text while the engine is asked, as "Removing…". */
  busy?: string;
  /** For a refusal where the engine may or may not have done it; shown in the warning style. */
  unknownText?: Words;
  isProblemAtTop?: boolean;
  /** Takes the focus back on close when it was lost, for a question raised from a field and not from a button. */
  opener?: () => HTMLElement | null | undefined;
  /** The main region of the window, for when what had the focus is gone. */
  fallbackFocus?: () => void;
  onClose: () => void;
  onConfirm: (checked: ReadonlySet<string>) => void | Promise<Problem | undefined>;
}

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

function RefusalAlert(props: { problem: Problem; unknownText: Words | undefined }) {
  const isUnknown = () => isUnknownProblem(props.problem);
  const words = () => (isUnknown() ? (props.unknownText ?? problemText(props.problem)) : problemText(props.problem));
  return (
    <InlineAlert severity={isUnknown() ? "warning" : "danger"}>
      <Prose text={words()} />
    </InlineAlert>
  );
}

/** The safe button has the focus, so Enter and Esc both keep things as they are. */
export function ConfirmDialog(props: ConfirmDialogProps) {
  let content: HTMLDivElement | undefined;
  const focusSafeButton = (event: Event) => {
    event.preventDefault();
    content?.querySelector<HTMLButtonElement>(".bw-confirm-buttons button")?.focus();
  };
  const returnFocus = rememberOpener();
  const giveFocusBack = () => {
    if (!returnFocus(props.opener?.())) {
      props.fallbackFocus?.();
    }
  };
  const options = createChecked(props.checks ?? []);
  const isMissing = () => props.requires !== undefined && !options.checked().has(props.requires);
  const [isBusy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<Problem>();
  ignoreTypedAhead();
  // The refusal is read where the person is: on the safe button, never on the page behind.
  createEffect(on(problem, (text) => text !== undefined && content?.querySelector<HTMLButtonElement>(".bw-confirm-buttons button")?.focus(), { defer: true }));
  const close = () => !isBusy() && props.onClose();
  const hold = async (work: Promise<Problem | undefined>) => {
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
  const cover = useCover();
  // Back from Start failed the question may no longer hold, so it closes, unless it holds an unknown outcome that is read first.
  const holdsUnknown = () => {
    const shown = problem();
    return shown !== undefined && isUnknownProblem(shown);
  };
  createEffect(on(cover.restarts, () => !isBusy() && !holdsUnknown() && props.onClose(), { defer: true }));
  return (
    <AlertDialog open={!cover.isOn()} onOpenChange={(isOpen) => !isOpen && close()} modal>
      <AlertDialog.Portal>
        <AlertDialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-sheet-position bw-confirm-position">
          <AlertDialog.Content ref={content} class="bw-sheet bw-confirm" onOpenAutoFocus={focusSafeButton} onCloseAutoFocus={giveFocusBack}>
            <AlertDialog.Title class="bw-confirm-title">
              <AttributedTitle fromPlugin={props.fromPlugin}>
                <Prose text={props.title} />
              </AttributedTitle>
            </AlertDialog.Title>
            <Show when={props.isProblemAtTop === true && problem()}>{(shown) => <RefusalAlert problem={shown()} unknownText={props.unknownText} />}</Show>
            <AlertDialog.Description class="bw-confirm-body">
              <Prose text={props.body} />
            </AlertDialog.Description>
            <Show when={props.warning}>
              {(text) => (
                <InlineAlert severity="warning">
                  <Prose text={text()} />
                </InlineAlert>
              )}
            </Show>
            <Show when={props.checks}>{(checks) => <Options checks={checks()} options={options} />}</Show>
            <Show when={props.isProblemAtTop !== true && problem()}>{(shown) => <RefusalAlert problem={shown()} unknownText={props.unknownText} />}</Show>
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
