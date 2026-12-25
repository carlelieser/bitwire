import { createEffect, createSignal, Match, on, onCleanup, Switch } from "solid-js";

import { Banner, Button, ProgressBar } from "../components";
import { followBannerFocus } from "./bannerFocus";
import { banner, type Connection } from "./connection";
import { failureMessage } from "./failure";

/** What the connection says over a window while the engine is starting, restarting, or away. `mainRegion` is where the focus goes when its place is gone. */
export function ConnectionBanner(props: { connection: Connection; onRestart: () => void; mainRegion?: () => HTMLElement | null | undefined }) {
  const [now, setNow] = createSignal(Date.now());
  const ticker = setInterval(() => setNow(Date.now()), 100);
  onCleanup(() => clearInterval(ticker));
  const state = () => banner(props.connection, now());
  const returnFocus = followBannerFocus(() => props.mainRegion?.());
  createEffect(on(() => (props.connection.kind === "failed" ? "failed" : state()), returnFocus, { defer: true }));
  return (
    <Switch>
      <Match when={props.connection.kind === "failed" && props.connection}>
        {(failed) => (
          <Banner severity="danger" actions={<Button onClick={props.onRestart}>Restart engine</Button>}>
            {failureMessage(failed() as Extract<Connection, { kind: "failed" }>)}
          </Banner>
        )}
      </Match>
      <Match when={state() === "starting"}>
        <Banner severity="info" actions={<ProgressBar label="Starting engine" />}>
          Starting engine…
        </Banner>
      </Match>
      <Match when={state() === "slow"}>
        <Banner severity="warning" actions={<ProgressBar label="Starting engine" />}>
          The engine is taking longer than usual.
        </Banner>
      </Match>
      <Match when={state() === "restarting"}>
        <Banner severity="info" actions={<ProgressBar label="Restarting engine" />}>
          Restarting engine…
        </Banner>
      </Match>
      <Match when={state() === "stopped"}>
        <Banner severity="warning" actions={<Button onClick={props.onRestart}>Restart engine</Button>}>
          Engine stopped. Reconnecting…
        </Banner>
      </Match>
    </Switch>
  );
}
