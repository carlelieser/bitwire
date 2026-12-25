import { Match, Switch } from "solid-js";

import { Prose } from "../components";
import { message, sentence } from "../i18n";
import type { Connection } from "./connection";

/** The status bar's words for the connection. */
export function StatusText(props: { connection: Connection }) {
  return (
    <Switch fallback={<span>{message("engine-status-connecting")}</span>}>
      <Match when={props.connection.kind === "stopped"}>{message("engine-status-not-connected")}</Match>
      <Match when={props.connection.kind === "connected" && props.connection}>
        {(connected) => {
          const info = () => (connected() as Extract<Connection, { kind: "connected" }>).info;
          return (
            <span class="numeric">{<Prose text={sentence("engine-status-connected", { engine: info().engine, api: String(info().apiVersion) })} />}</span>
          );
        }}
      </Match>
    </Switch>
  );
}
