import { Dialog } from "@kobalte/core/dialog";
import { createComputed, type JSX, on } from "solid-js";

import { useCover } from "./cover";
import { rememberOpener } from "./sheetFocus";

import "./commandSurface.css";

export interface CommandSurfaceProps {
  /** The accessible name. */
  label: string;
  isOpen: boolean;
  onClose: () => void;
  children: JSX.Element;
}

/** A floating panel over the dimmed window, near the top, with no title bar: focus stays inside, Esc closes (FEATURES §5 "Command palette"). */
export function CommandSurface(props: CommandSurfaceProps) {
  let returnFocus: () => void = () => undefined;
  // Before the panel mounts and takes focus: this component outlives each opening.
  createComputed(on(() => props.isOpen, (isOpen) => isOpen && (returnFocus = rememberOpener())));
  const cover = useCover();
  return (
    <Dialog open={props.isOpen && !cover.isOn()} onOpenChange={(isOpen) => !isOpen && props.onClose()} modal>
      <Dialog.Portal>
        <Dialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-command-position">
          <Dialog.Content class="bw-command" aria-label={props.label} onCloseAutoFocus={() => returnFocus()}>
            {props.children}
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
