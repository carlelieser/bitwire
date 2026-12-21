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
import type { Shell } from "../shell";
import { createClientNotifier } from "../alerts/clientNotifier";
import { ToastHost, toasts } from "../components";
import type { JobView } from "../engine/rpc.gen";
import { added as addedNotification } from "../notify/wording";
import type { ClientSettingsStore } from "../settings/client";
import { AddDialog } from "./AddDialog";
import { createDropTarget } from "./drop";
import { DropHint } from "./DropHint";
import { receiveAddRequests } from "./incoming";
import { createAddSession } from "./session";

export interface AddWindowProps {
  transport: EngineTransport;
  shell: Shell;
  client: ClientSettingsStore;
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
        <StandaloneDialog {...props} />
      </Show>
    </>
  );
}

function StandaloneDialog(props: AddWindowProps) {
  const api = new EngineApi(props.transport);
  const table = new JobTable();
  const sync = new JobSync(api, table, () => undefined);
  onCleanup(() => sync.stop());
  void sync.start(props.transport);
  const added = createAddSession();
  receiveAddRequests(props.shell, (text) => (added.isOpen() ? added.offer(text) : added.open(text)));
  const isDropOver = createDropTarget(added.offer);
  const close = () => void props.shell.closeAddWindow();
  const notifier = createClientNotifier(props.shell, props.client);
  /** This window opens only while the main window is hidden, so the person hears of the jobs by notification. */
  const onAdded = (jobs: JobView[]) => {
    close();
    void notifier.post("added", addedNotification(jobs));
  };
  return (
    <Show when={added.isOpen()}>
      <DropHint isOver={isDropOver} />
      <AddDialog
          api={api}
          isStandalone
          initial={added.initial() ?? ""}
          arrival={added.arrival}
          findJob={(input) => table.withInput(input)?.job}
          sizeBase={sizeBase(navigator.platform)}
          isMac={/mac/i.test(navigator.platform)}
          onClose={close}
          onAdded={onAdded}
          chooseFolder={props.shell.chooseFolder}
        />
    </Show>
  );
}
