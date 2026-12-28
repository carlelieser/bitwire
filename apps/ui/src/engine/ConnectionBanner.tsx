import { createEffect, createSignal, Match, on, onCleanup, Switch } from "solid-js";

import { Banner, Button, ProgressBar } from "../components";
import { message } from "../i18n";
import { followBannerFocus } from "./bannerFocus";
import { banner, type Connection } from "./connection";
import { failureMessage } from "./failure";

/** `mainRegion` is where the focus goes when its place is gone. */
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
          <Banner severity="danger" actions={<Button onClick={props.onRestart}>{message("engine-banner-restart")}</Button>}>
            {failureMessage(failed() as Extract<Connection, { kind: "failed" }>)}
          </Banner>
        )}
      </Match>
      <Match when={state() === "starting"}>
        <Banner severity="info" actions={<ProgressBar label={message("engine-banner-starting-label")} />}>
          {message("engine-banner-starting")}
        </Banner>
      </Match>
      <Match when={state() === "slow"}>
        <Banner severity="warning" actions={<ProgressBar label={message("engine-banner-starting-label")} />}>
          {message("engine-banner-slow")}
        </Banner>
      </Match>
      <Match when={state() === "restarting"}>
        <Banner severity="info" actions={<ProgressBar label={message("engine-banner-restarting-label")} />}>
          {message("engine-banner-restarting")}
        </Banner>
      </Match>
      <Match when={state() === "stopped"}>
        <Banner severity="warning" actions={<Button onClick={props.onRestart}>{message("engine-banner-restart")}</Button>}>
          {message("engine-banner-stopped")}
        </Banner>
      </Match>
    </Switch>
  );
}
