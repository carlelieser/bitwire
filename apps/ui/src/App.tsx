import { createEffect, createMemo, createSignal, Match, onCleanup, Show, Switch } from "solid-js";

import { ToastHost, toasts } from "./components";
import { type Connection, isListDimmed } from "./engine/connection";
import { ConnectionBanner } from "./engine/ConnectionBanner";
import { type FailedConnection, StartFailed } from "./engine/StartFailed";
import { EngineApi } from "./engine/rpc.gen";
import { BROWSER_SCHEDULER, type Scheduler } from "./engine/scheduler";
import { createConnection, type EngineConnection } from "./engine/session";
import type { EngineInfo, EngineTransport } from "./engine/transport";
import { JobsView } from "./jobs/JobsView";
import { createSearchInput } from "./jobs/searchLive";
import { StatusLimit } from "./limits/StatusLimit";
import { PluginsProvider, usePlugins } from "./plugins/context";
import { followTray } from "./plugins/followTray";
import { engineJobs } from "./plugins/signInRetry";
import type { PluginGateway } from "./plugins/gateway";
import { createSpeedLimit } from "./limits/speedLimit";
import { createEngineSettings } from "./settings/engine";
import { createQueueControls } from "./sidebar/queueControls";
import { Sidebar } from "./sidebar/Sidebar";
import { reportShownView } from "./sidebar/shownView";
import { createSidebarState } from "./sidebar/state";
import { ALL, type View } from "./sidebar/views";
import { type ClientSettingsStore, ROW_HEIGHTS } from "./settings/client";
import type { Shell } from "./shell";
import { UpdateNotice } from "./update/UpdateNotice";
import { createWelcomeGate } from "./welcome/gate";
import { BUILT_STEPS } from "./welcome/steps";
import { WelcomeFlow } from "./welcome/WelcomeFlow";
import { WindowSkeleton } from "./welcome/WindowSkeleton";

export interface AppProps {
  transport: EngineTransport;
  shell: Shell;
  client: ClientSettingsStore;
  /** The engine's plugins; without, the engine's gateway, which has none yet. */
  plugins?: PluginGateway | undefined;
  /** When delayed reads run; the browser's timers unless a test moves time by hand. */
  scheduler?: Scheduler;
}

/** The window draws at once; the engine connection fills in (FEATURES §5). */
export function App(props: AppProps) {
  const engine = createConnection(props.transport);
  createSettingsShortcut(props.shell);
  return (
    <Switch
      fallback={
        <PluginsProvider gateway={props.plugins} ports={props.shell} jobs={engineJobs(new EngineApi(props.transport))}>
          <FirstScreen {...props} engine={engine} />
        </PluginsProvider>
      }
    >
      <Match when={engine.connection().kind === "failed" && engine.connection()}>
        {(failed) => <StartFailed failure={failed() as FailedConnection} shell={props.shell} onRestart={engine.start} />}
      </Match>
    </Switch>
  );
}

/** Before the main window's content, the welcome flow, when the data folder has not been set up (FEATURES F-5.1). */
function FirstScreen(props: AppProps & { engine: EngineConnection }) {
  const settings = createEngineSettings(new EngineApi(props.transport), props.transport, props.engine.isConnected);
  const gate = createWelcomeGate(settings, props.engine.connection);
  const [landing, setLanding] = createSignal<View>();
  return (
    <Switch>
      <Match when={gate() === "unread"}>
        <WindowSkeleton />
      </Match>
      <Match when={gate() === "flow"}>
        <WelcomeFlow steps={BUILT_STEPS} engine={settings} shell={props.shell} onFinish={() => setLanding(ALL)} />
      </Match>
      <Match when={gate() === "window"}>
        <Window {...props} landing={landing()} />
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

function Window(props: AppProps & { engine: EngineConnection; landing: View | undefined }) {
  const sidebar = createSidebarState(localStorage);
  createEffect(() => {
    const landed = props.landing;
    if (landed !== undefined) {
      sidebar.select(landed);
    }
  });
  const searchInput = createSearchInput();
  onCleanup(props.shell.onShowView(sidebar.selectKey));
  reportShownView(sidebar.view, props.shell.viewShown);
  followTray(usePlugins(), props.shell);
  const connection = () => props.engine.connection();
  const isDimmed = () => isListDimmed(connection());
  const api = new EngineApi(props.transport);
  const queueControls = createQueueControls(api, sidebar);
  const limit = createSpeedLimit(api, props.transport, () => connection().kind === "connected");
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
        <ConnectionBanner connection={connection()} onRestart={props.engine.restart} />
        <Show when={session()} keyed fallback={<div class="job-list" aria-busy={true} />}>
          <JobsView transport={props.transport} shell={props.shell} sidebar={sidebar} isDimmed={isDimmed} rowHeight={ROW_HEIGHTS[props.client.settings().density]} skipAddDialog={() => props.client.settings().skipAddDialog} client={props.client} limit={limit} onRestartEngine={props.engine.restart} searchInput={searchInput} scheduler={props.scheduler ?? BROWSER_SCHEDULER} />
        </Show>
      </main>
      <footer class="status-bar">
        <StatusLimit limit={limit} isDimmed={isDimmed()} />
        <StatusText connection={connection()} />
        <UpdateNotice shell={props.shell} />
      </footer>
    </div>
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
