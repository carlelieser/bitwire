// The add dialog in a window of its own, for when the main window is hidden
// (FEATURES §5 "Add dialog"). The dialog is the one the main window shows;
// a start's files that aren't on this computer are told here too.

import { createMemo, Show } from "solid-js";

import { EngineApi } from "../engine/rpc.gen";
import { ConnectionBanner } from "../engine/ConnectionBanner";
import { createConnection } from "../engine/session";
import type { EngineTransport } from "../engine/transport";
import { sizeBase } from "../jobs/format";
import type { PluginGateway } from "../plugins/gateway";
import { createListedMethods, EnginePlugins, type PluginsFor } from "../plugins/EnginePlugins";
import type { Shell } from "../shell";
import { ToastHost, toasts } from "../components";
import { CategoriesProvider } from "../categories/context";
import { createLiveCategories } from "../categories/live";
import { AddDialog } from "./AddDialog";
import { createDropTarget } from "./drop";
import { DropHint } from "./DropHint";
import { receiveAddRequests } from "./incoming";
import { showStartRefusals } from "./refused";
import { createAddSession } from "./session";
import { reportAdded } from "./standalone";

export interface AddWindowProps {
  transport: EngineTransport;
  shell: Shell;
  /** Plugins the window is given as they are. */
  plugins?: PluginGateway | undefined;
  /** The gateway for the methods `api.hello` listed (A-103); without either, the window shows no plugins. */
  pluginsFor?: PluginsFor | undefined;
}

export function AddWindow(props: AddWindowProps) {
  const engine = createConnection(props.transport);
  showStartRefusals(props.shell);
  /** Whether the window has been connected once: the dialog mounts then and is never built again, so what was typed stays across a reconnect, and what the engine owns is read again for each connection (#441). */
  const hasConnected = createMemo<boolean>((was) => was || engine.connection().kind === "connected", false);
  const listed = createListedMethods(engine.connection);
  return (
    <>
      <ToastHost queue={toasts} />
      <ConnectionBanner connection={engine.connection()} onRestart={engine.restart} mainRegion={() => document.getElementById("add-inputs")} />
      <Show when={hasConnected()}>
        <EnginePlugins listed={listed} plugins={props.plugins} pluginsFor={props.pluginsFor} ports={props.shell} generation={engine.generation}>
          <StandaloneDialog {...props} />
        </EnginePlugins>
      </Show>
    </>
  );
}

function StandaloneDialog(props: AddWindowProps) {
  const api = new EngineApi(props.transport);
  const categories = createLiveCategories(api, props.transport);
  const added = createAddSession();
  receiveAddRequests(props.shell, (text) => (added.isOpen() ? added.offer(text) : added.open(text)));
  const isDropOver = createDropTarget(added.offer);
  const close = () => void props.shell.closeAddWindow();
  return (
    <Show when={added.isOpen()}>
      <DropHint isOver={isDropOver} />
      <CategoriesProvider value={categories}>
      <AddDialog
          api={api}
          transport={props.transport}
          isStandalone
          initial={added.initial() ?? ""}
          arrival={added.arrival}
          sizeBase={sizeBase(navigator.platform)}
          isMac={/mac/i.test(navigator.platform)}
          onClose={close}
          onAdded={(added, notice) => reportAdded(props.shell, added.jobs, notice)}
          chooseFolder={props.shell.chooseFolder}
        />
      </CategoriesProvider>
    </Show>
  );
}
