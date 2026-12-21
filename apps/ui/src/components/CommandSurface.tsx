import { Dialog } from "@kobalte/core/dialog";
import type { JSX } from "solid-js";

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
  return (
    <Dialog open={props.isOpen} onOpenChange={(isOpen) => !isOpen && props.onClose()} modal>
      <Dialog.Portal>
        <Dialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-command-position">
          <Dialog.Content class="bw-command" aria-label={props.label}>
            {props.children}
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}
