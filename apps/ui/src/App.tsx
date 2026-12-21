import { createMemo, createSignal, Match, onCleanup, Show, Switch } from "solid-js";

import { Banner, Button, ProgressBar, ToastHost, toasts } from "./components";
import { banner, type Connection, isListDimmed } from "./engine/connection";
import { type FailedConnection, StartFailed } from "./engine/StartFailed";
import { EngineApi } from "./engine/rpc.gen";
import { createConnection, type EngineConnection } from "./engine/session";
import type { EngineInfo, EngineTransport } from "./engine/transport";
import { JobsView } from "./jobs/JobsView";
import { createQueueControls } from "./sidebar/queueControls";
import { Sidebar } from "./sidebar/Sidebar";
import { reportShownView } from "./sidebar/shownView";
import { createSidebarState } from "./sidebar/state";
import { type ClientSettingsStore, ROW_HEIGHTS } from "./settings/client";
import type { Shell } from "./shell";
import { UpdateNotice } from "./update/UpdateNotice";

export interface AppProps {
  transport: EngineTransport;
  shell: Shell;
  client: ClientSettingsStore;
}

/** The window draws at once; the engine connection fills in (FEATURES §5). */
export function App(props: AppProps) {
  const engine = createConnection(props.transport);
  createSettingsShortcut(props.shell);
  return (
    <Switch fallback={<Window {...props} engine={engine} />}>
      <Match when={engine.connection().kind === "failed" && engine.connection()}>
        {(failed) => <StartFailed failure={failed() as FailedConnection} shell={props.shell} onRestart={engine.start} />}
      </Match>
    </Switch>
  );
}

/** ⌘, or Ctrl+, opens the settings; on macOS the app menu also has it. */
function createSettingsShortcut(shell: Shell) {
  const isMac = /mac/i.test(navigator.platform);
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "," && (isMac ? event.metaKey : event.ctrlKey)) {
      event.preventDefault();
      void shell.openSettings();
    }
  };
  document.addEventListener("keydown", onKey);
  onCleanup(() => document.removeEventListener("keydown", onKey));
}

function Window(props: AppProps & { engine: EngineConnection }) {
  const [now, setNow] = createSignal(Date.now());
  const ticker = setInterval(() => setNow(Date.now()), 100);
  onCleanup(() => clearInterval(ticker));
  const sidebar = createSidebarState(localStorage);
  onCleanup(props.shell.onShowView(sidebar.selectKey));
  reportShownView(sidebar.view, props.shell.viewShown);
  const connection = () => props.engine.connection();
  const isDimmed = () => isListDimmed(connection());
  const queueControls = createQueueControls(new EngineApi(props.transport), sidebar);
  /** The last session, so the list keeps its data while the engine is away and loads again after. */
  const session = createMemo<EngineInfo | undefined>((previous) => {
    const current = connection();
    return current.kind === "connected" ? current.info : previous;
  });
  return (
    <div class="window">
      <ToastHost queue={toasts} />
      <Sidebar state={sidebar} controls={queueControls} isDimmed={isDimmed} isMac={/mac/i.test(navigator.platform)} chooseFolder={props.shell.chooseFolder} />
      <main class="content">
        <ConnectionBanner state={banner(connection(), now())} onRestart={props.engine.restart} />
        <Show when={session()} keyed fallback={<div class="job-list" aria-busy={true} />}>
          <JobsView transport={props.transport} shell={props.shell} sidebar={sidebar} isDimmed={isDimmed} rowHeight={ROW_HEIGHTS[props.client.settings().density]} />
        </Show>
      </main>
      <footer class="status-bar">
        <StatusText connection={connection()} />
        <UpdateNotice shell={props.shell} />
      </footer>
    </div>
  );
}

function ConnectionBanner(props: { state: ReturnType<typeof banner>; onRestart: () => void }) {
  return (
    <Switch>
      <Match when={props.state === "starting"}>
        <Banner severity="info" actions={<ProgressBar label="Starting engine" />}>
          Starting engine…
        </Banner>
      </Match>
      <Match when={props.state === "slow"}>
        <Banner severity="warning" actions={<ProgressBar label="Starting engine" />}>
          The engine is taking longer than usual.
        </Banner>
      </Match>
      <Match when={props.state === "restarting"}>
        <Banner severity="info" actions={<ProgressBar label="Restarting engine" />}>
          Restarting engine…
        </Banner>
      </Match>
      <Match when={props.state === "stopped"}>
        <Banner severity="warning" actions={<Button onClick={props.onRestart}>Restart engine</Button>}>
          Engine stopped. Reconnecting…
        </Banner>
      </Match>
    </Switch>
  );
}

function StatusText(props: { connection: Connection }) {
  return (
    <Switch fallback={<span>Connecting…</span>}>
      <Match when={props.connection.kind === "stopped"}>Not connected</Match>
      <Match when={props.connection.kind === "connected" && props.connection}>
        {(connected) => {
          const info = () => (connected() as Extract<Connection, { kind: "connected" }>).info;
          return (
            <span>
              Connected · engine <span class="numeric">{info().engine}</span>, API <span class="numeric">{info().apiVersion}</span>
            </span>
          );
        }}
      </Match>
    </Switch>
  );
}
