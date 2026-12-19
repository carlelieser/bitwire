import { AlertDialog } from "@kobalte/core/alert-dialog";

import { Button } from "./Button";

export interface ConfirmDialogProps {
  title: string;
  body: string;
  /** The button that changes nothing. */
  keep: string;
  confirm: string;
  onClose: () => void;
  onConfirm: () => void;
}

/** A modal question; the safe button has the focus, so Enter and Esc both keep things as they are. */
export function ConfirmDialog(props: ConfirmDialogProps) {
  let content: HTMLDivElement | undefined;
  const focusSafeButton = (event: Event) => {
    event.preventDefault();
    content?.querySelector<HTMLButtonElement>(".bw-confirm-buttons button")?.focus();
  };
  const confirm = () => {
    props.onClose();
    props.onConfirm();
  };
  return (
    <AlertDialog open={true} onOpenChange={(isOpen) => !isOpen && props.onClose()} modal>
      <AlertDialog.Portal>
        <AlertDialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-sheet-position bw-confirm-position">
          <AlertDialog.Content ref={content} class="bw-sheet bw-confirm" onOpenAutoFocus={focusSafeButton}>
            <AlertDialog.Title class="bw-confirm-title">{props.title}</AlertDialog.Title>
            <AlertDialog.Description class="bw-confirm-body">{props.body}</AlertDialog.Description>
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
