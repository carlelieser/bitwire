import { Dialog } from "@kobalte/core/dialog";
import { Puzzle } from "lucide-solid";
import { type JSX, Show } from "solid-js";

import { focusMarked, rememberOpener } from "./sheetFocus";

export interface SheetProps {
  title: string;
  /**
   * The plugin whose content the sheet shows. The app draws "From {plugin}"
   * first in the title area, so nothing a plugin writes can start it or
   * pass for the app's own words.
   */
  fromPlugin?: string | undefined;
  /** Pixels; 640 unless given. */
  width?: number;
  isOpen: boolean;
  onClose: () => void;
  children: JSX.Element;
  footer: JSX.Element;
}

/** A modal sheet over the main window: focus stays inside, Esc closes (DESIGN §2). */
export function Sheet(props: SheetProps) {
  const returnFocus = rememberOpener();
  return (
    <Dialog open={props.isOpen} onOpenChange={(isOpen) => !isOpen && props.onClose()} modal>
      <Dialog.Portal>
        <Dialog.Overlay class="bw-sheet-scrim" />
        <div class="bw-sheet-position">
          <Dialog.Content class="bw-sheet" onOpenAutoFocus={focusMarked} onCloseAutoFocus={returnFocus} style={props.width === undefined ? undefined : { "--sheet-width": `${props.width}px` }}>
            <Dialog.Title class="bw-sheet-title">
              <Show when={props.fromPlugin}>
                {(plugin) => (
                  <>
                    <PluginSource plugin={plugin()} />{" "}
                  </>
                )}
              </Show>
              <span class="bw-sheet-title-text">{props.title}</span>
            </Dialog.Title>
            <div class="bw-sheet-body">{props.children}</div>
            <div class="bw-sheet-footer">{props.footer}</div>
          </Dialog.Content>
        </div>
      </Dialog.Portal>
    </Dialog>
  );
}

/** The app's own line naming the plugin a sheet comes from; part of the title, so it is read first. */
function PluginSource(props: { plugin: string }) {
  return (
    <span class="bw-sheet-source">
      <Puzzle size={12} aria-hidden="true" />
      <span>From {props.plugin}</span>
    </span>
  );
}

/** What a screen reader reads with the sheet's title when it opens; inside a sheet's content only. */
export function SheetDescription(props: { children: JSX.Element }) {
  return (
    <Dialog.Description as="div" class="bw-sheet-description">
      {props.children}
    </Dialog.Description>
  );
}
