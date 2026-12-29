import { Dialog } from "@kobalte/core/dialog";
import type { JSX } from "solid-js";

import { BROWSER_SCHEDULER, type Scheduler } from "../engine/scheduler";
import type { Words } from "../i18n";
import { useCover } from "./cover";
import { AttributedTitle } from "./PluginSource";
import { Prose } from "./Prose";
import { focusMarked, rememberOpener } from "./sheetFocus";

export interface SheetProps {
  title: Words;
  /** The app draws "From {plugin}" first in the title, so nothing a plugin writes can pass for the app's own words. */
  fromPlugin?: string | undefined;
  /** Pixels; 640 unless given. */
  width?: number;
  isOpen: boolean;
  onClose: () => void;
  children: JSX.Element;
  footer: JSX.Element;
  scheduler?: Scheduler;
}

/** DESIGN §2. */
export function Sheet(props: SheetProps) {
  const scheduler = props.scheduler ?? BROWSER_SCHEDULER;
  const returnFocus = rememberOpener();
  const cover = useCover();
  return (
    <Dialog open={props.isOpen && !cover.isOn()} onOpenChange={(isOpen) => !isOpen && props.onClose()} modal>
      <Dialog.Portal>
        <Dialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-sheet-position">
          <Dialog.Content class="bw-sheet" onOpenAutoFocus={(event) => focusMarked(event, scheduler)} onCloseAutoFocus={() => returnFocus()} style={props.width === undefined ? undefined : { "--sheet-width": `${props.width}px` }}>
            <Dialog.Title class="bw-sheet-title">
              <AttributedTitle fromPlugin={props.fromPlugin}>
                <Prose text={props.title} />
              </AttributedTitle>
            </Dialog.Title>
            <div class="bw-sheet-body">{props.children}</div>
            <div class="bw-sheet-footer">{props.footer}</div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}

export function SheetDescription(props: { children: JSX.Element }) {
  return (
    <Dialog.Description as="div" class="bw-sheet-description">
      {props.children}
    </Dialog.Description>
  );
}
