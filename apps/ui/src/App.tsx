import { type Accessor, createMemo, Match, onCleanup, Show, Switch } from "solid-js";

import { showStartRefusals } from "./add/refused";
import { ToastHost, toasts } from "./components";
import { isListDimmed } from "./engine/connection";
import { ConnectionBanner } from "./engine/ConnectionBanner";
import { StatusText } from "./engine/StatusText";
import { type FailedConnection, StartFailed } from "./engine/StartFailed";
import { EngineApi } from "./engine/rpc.gen";
import { BROWSER_SCHEDULER, type Scheduler } from "./engine/scheduler";
import { createConnection, type EngineConnection } from "./engine/session";
import type { EngineTransport } from "./engine/transport";
import { JobsView } from "./jobs/JobsView";
import { StatusLimit } from "./limits/StatusLimit";
import { PluginsProvider, usePlugins } from "./plugins/context";
import { followTray } from "./plugins/followTray";
import { engineJobs } from "./plugins/signInRetry";
import type { PluginGateway } from "./plugins/gateway";
import { createSpeedLimit } from "./limits/speedLimit";
import { createEngineSettings, type EngineSettingsStore } from "./settings/engine";
import { createQueueControls } from "./sidebar/queueControls";
import { Sidebar } from "./sidebar/Sidebar";
import { reportShownView } from "./sidebar/shownView";
import { createSidebarState } from "./sidebar/state";
import type { View } from "./sidebar/views";
import { type ClientSettingsStore, ROW_HEIGHTS } from "./settings/client";
import type { Shell } from "./shell";
import { UpdateNotice } from "./update/UpdateNotice";
import { afterFlow, followFlowEnd, followLanding, replayEarlyRequests, reportSetupState } from "./welcome/beforeWindow";
import { createWelcomeGate, type WelcomeGate, type WelcomeGateStore } from "./welcome/gate";
import { createWindowMemory, type WindowMemory } from "./welcome/windowMemory";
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
  const settings = createEngineSettings(new EngineApi(props.transport), props.transport, engine.isConnected);
  const welcome = createWelcomeGate(settings, engine.connection);
  createSettingsShortcut(props.shell, welcome.gate);
  reportSetupState(props.shell, welcome.gate);
  const stopRunSetup = props.shell.onRunSetup?.(() => welcome.runAgain() && props.shell.refuseSetup?.());
  onCleanup(() => stopRunSetup?.());
  /** Made here, as the gate is, so the window starts again from it after the flow run again. */
  const memory = createWindowMemory();
  /** Made here, not in `FirstScreen`, which Start failed unmounts, so a request held during the flow survives Start failed and Restart. */
  const shell = replayEarlyRequests(props.shell, welcome.gate);
  return (
    <Switch
      fallback={
        <PluginsProvider gateway={props.plugins} ports={props.shell} jobs={engineJobs(new EngineApi(props.transport))} generation={engine.generation}>
          <FirstScreen {...props} shell={shell} engine={engine} settings={settings} welcome={welcome} memory={memory} />
        </PluginsProvider>
      }
    >
      <Match when={engine.connection().kind === "failed" && engine.connection()}>
        {(failed) => <FailedScreen failure={failed() as FailedConnection} shell={props.shell} onRestart={engine.restart} onJoin={engine.join} />}
      </Match>
    </Switch>
  );
}

/** Start failed, with the toasts a start's refused files give, so they are told even when the engine never comes. */
function FailedScreen(props: { failure: FailedConnection; shell: Shell; onRestart: () => void; onJoin: () => void }) {
  showStartRefusals(props.shell);
  return (
    <>
      <ToastHost queue={toasts} />
      <StartFailed failure={props.failure} shell={props.shell} onRestart={props.onRestart} onJoin={props.onJoin} />
    </>
  );
}

interface FirstScreenProps extends AppProps {
  engine: EngineConnection;
  settings: EngineSettingsStore;
  welcome: WelcomeGateStore;
  memory: WindowMemory;
}

/** Before the main window's content, the welcome flow, when the data folder has not been set up (FEATURES F-5.1). */
function FirstScreen(props: FirstScreenProps) {
  const { isAfterFlow, landing } = followFlowEnd(props.welcome);
  return (
    <Switch>
      <Match when={props.welcome.gate() === "unread"}>
        <WindowSkeleton connection={props.engine.connection()} onRestart={props.engine.restart} />
      </Match>
      <Match when={props.welcome.gate() === "flow"}>
        <WelcomeFlow
          steps={BUILT_STEPS}
          engine={props.settings}
          shell={props.shell}
          connection={props.engine.connection()}
          onRestartEngine={props.engine.restart}
          isMarkFixed={props.welcome.isMarkFixed}
          onFinish={props.welcome.leave}
          onEnding={props.welcome.setEnding}
          onLeave={props.welcome.leave}
          isAgain={props.welcome.isAgain}
        />
      </Match>
      <Match when={props.welcome.gate() === "window"}>
        <Window {...props} landing={landing()} isAfterFlow={isAfterFlow()} />
      </Match>
    </Switch>
  );
}

/** ⌘, or Ctrl+, opens the settings, after the welcome flow when it is open; on macOS the app menu also has it. */
function createSettingsShortcut(shell: Shell, gate: Accessor<WelcomeGate>) {
  const isMac = /mac/i.test(navigator.platform);
  const open = afterFlow(gate, () => void shell.openSettings(undefined, "shortcut"));
  const onKey = (event: KeyboardEvent) => {
    if (event.key === "," && (isMac ? event.metaKey : event.ctrlKey)) {
      event.preventDefault();
      open();
    }
  };
  document.addEventListener("keydown", onKey);
  onCleanup(() => document.removeEventListener("keydown", onKey));
}

function Window(props: AppProps & { settings: EngineSettingsStore; engine: EngineConnection; memory: WindowMemory; landing: View | undefined; isAfterFlow: boolean }) {
  let content: HTMLElement | undefined;
  const sidebar = createSidebarState(localStorage);
  followLanding(sidebar, props, () => content);
  onCleanup(props.shell.onShowView(sidebar.selectKey));
  reportShownView(sidebar.view, props.shell.viewShown);
  followTray(usePlugins(), props.shell);
  showStartRefusals(props.shell);
  const connection = () => props.engine.connection();
  const isDimmed = () => isListDimmed(connection());
  const api = new EngineApi(props.transport);
  const queueControls = createQueueControls(api, sidebar);
  const limit = createSpeedLimit(api, props.transport, () => connection().kind === "connected");
  /** Whether the window has been connected once: the list mounts then and is never built again, so a reconnect keeps what the person was doing, and what the engine owns is read again for each connection (#441). */
  const hasConnected = createMemo<boolean>((was) => was || connection().kind === "connected", false);
  return (
    <div class="window">
      <ToastHost queue={toasts} />
      <Sidebar state={sidebar} controls={queueControls} isDimmed={isDimmed} isMac={/mac/i.test(navigator.platform)} chooseFolder={props.shell.chooseFolder} />
      <main class="content" tabindex="-1" ref={content}>
        <ConnectionBanner connection={connection()} onRestart={props.engine.restart} mainRegion={() => content?.querySelector<HTMLElement>(".job-grid") ?? content} />
        <Show when={hasConnected()} fallback={<div class="job-list" aria-busy={true} />}>
          <JobsView transport={props.transport} shell={props.shell} sidebar={sidebar} isDimmed={isDimmed} rowHeight={ROW_HEIGHTS[props.client.settings().density]} skipAddDialog={() => props.client.settings().skipAddDialog} client={props.client} limit={limit} proxyMode={() => props.settings.view()?.["proxy.mode"]} onRestartEngine={props.engine.restart} searchInput={props.memory.search} selection={props.memory.selection} scheduler={props.scheduler ?? BROWSER_SCHEDULER} />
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
