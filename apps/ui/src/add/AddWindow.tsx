// The add dialog in a window of its own, for when the main window is hidden
// (FEATURES §5 "Add dialog"). The dialog is the one the main window shows.

import { createMemo, onCleanup, Show } from "solid-js";

import { EngineApi } from "../engine/rpc.gen";
import { ConnectionBanner } from "../engine/ConnectionBanner";
import { createConnection } from "../engine/session";
import type { EngineInfo, EngineTransport } from "../engine/transport";
import { sizeBase } from "../jobs/format";
import { JobSync } from "../jobs/sync";
import { JobTable } from "../jobs/table";
import type { PluginGateway } from "../plugins/gateway";
import { PluginsProvider } from "../plugins/context";
import type { Shell } from "../shell";
import { ToastHost, toasts } from "../components";
import { CategoriesProvider } from "../categories/context";
import { createLiveCategories } from "../categories/live";
import { AddDialog } from "./AddDialog";
import { createDropTarget } from "./drop";
import { DropHint } from "./DropHint";
import { receiveAddRequests } from "./incoming";
import { createAddSession } from "./session";
import { reportAdded } from "./standalone";

export interface AddWindowProps {
  transport: EngineTransport;
  shell: Shell;
  /** The engine's plugins; without, the engine's gateway, which has none yet. */
  plugins?: PluginGateway | undefined;
}

export function AddWindow(props: AddWindowProps) {
  const engine = createConnection(props.transport);
  /** The last session, so the dialog and what was typed stay while the engine is away. */
  const session = createMemo<EngineInfo | undefined>((previous) => {
    const current = engine.connection();
    return current.kind === "connected" ? current.info : previous;
  });
  return (
    <>
      <ToastHost queue={toasts} />
      <ConnectionBanner connection={engine.connection()} onRestart={engine.restart} />
      <Show when={session()} keyed>
        <PluginsProvider gateway={props.plugins} ports={props.shell}>
          <StandaloneDialog {...props} />
        </PluginsProvider>
      </Show>
    </>
  );
}

function StandaloneDialog(props: AddWindowProps) {
  const api = new EngineApi(props.transport);
  const categories = createLiveCategories(api, props.transport);
  const table = new JobTable();
  const sync = new JobSync(api, table, { changed: () => undefined });
  onCleanup(() => sync.stop());
  void sync.start(props.transport);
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
          findJob={(input) => table.withInput(input)?.job}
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
