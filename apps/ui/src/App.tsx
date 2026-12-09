import { createSignal, Match, onCleanup, Show, Switch } from "solid-js";

import { Banner, Button, ProgressBar } from "./components";
import { banner, connect, type Connection } from "./engine/connection";
import type { EngineTransport } from "./engine/transport";
import { JobsView } from "./jobs/JobsView";

export interface AppProps {
  transport: EngineTransport;
}

/** The window draws at once; the engine connection fills in (FEATURES §5). */
export function App(props: AppProps) {
  const [connection, setConnection] = createSignal<Connection>({ kind: "connecting", since: Date.now() });
  const [now, setNow] = createSignal(Date.now());
  const ticker = setInterval(() => setNow(Date.now()), 100);
  onCleanup(() => clearInterval(ticker));
  const start = () => void connect(props.transport, Date.now, setConnection);
  start();

  return (
    <Switch fallback={<Window connection={connection()} now={now()} transport={props.transport} />}>
      <Match when={connection().kind === "failed" && connection()}>
        {(failed) => <StartFailed cause={(failed() as { cause: string }).cause} onRestart={start} />}
      </Match>
    </Switch>
  );
}

function Window(props: { connection: Connection; now: number; transport: EngineTransport }) {
  return (
    <div class="window">
      <nav class="sidebar" aria-label="Views">
        <span class="wordmark">Bitwire</span>
      </nav>
      <main class="content">
        <ConnectingBanner state={banner(props.connection, props.now)} />
        <Show when={props.connection.kind === "connected"} fallback={<div class="job-list" aria-busy={true} />}>
          <JobsView transport={props.transport} />
        </Show>
      </main>
      <footer class="status-bar">
        <StatusText connection={props.connection} />
      </footer>
    </div>
  );
}

function ConnectingBanner(props: { state: ReturnType<typeof banner> }) {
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
    </Switch>
  );
}

function StatusText(props: { connection: Connection }) {
  return (
    <Switch fallback={<span>Connecting…</span>}>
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

function StartFailed(props: { cause: string; onRestart: () => void }) {
  return (
    <div class="start-failed" role="alert">
      <h1 class="title">Bitwire couldn't start the engine.</h1>
      <p>{props.cause}</p>
      <div class="actions">
        <Button variant="primary" onClick={props.onRestart}>
          Restart engine
        </Button>
      </div>
    </div>
  );
}
