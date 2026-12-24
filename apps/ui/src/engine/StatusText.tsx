import { Match, Switch } from "solid-js";

import type { Connection } from "./connection";

/** The status bar's words for the connection. */
export function StatusText(props: { connection: Connection }) {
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
