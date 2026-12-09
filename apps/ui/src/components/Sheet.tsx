import { Dialog } from "@kobalte/core/dialog";
import type { JSX } from "solid-js";

export interface SheetProps {
  title: string;
  isOpen: boolean;
  onClose: () => void;
  children: JSX.Element;
  footer: JSX.Element;
}

/** A modal sheet over the main window: focus stays inside, Esc closes (DESIGN §2). */
export function Sheet(props: SheetProps) {
  return (
    <Dialog open={props.isOpen} onOpenChange={(isOpen) => !isOpen && props.onClose()} modal>
      <Dialog.Portal>
        <Dialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-sheet-position">
          <Dialog.Content class="bw-sheet">
            <Dialog.Title class="bw-sheet-title">{props.title}</Dialog.Title>
            <div class="bw-sheet-body">{props.children}</div>
            <div class="bw-sheet-footer">{props.footer}</div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
