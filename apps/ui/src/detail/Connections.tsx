import { Index, Show } from "solid-js";

import { message } from "../i18n";

import type { JobView } from "../engine/rpc.gen";
import { formatSpeed, type SizeBase } from "../jobs/format";
import { rowLabel, splitHost } from "./connectionRow";
import { connectionStatus, connectionSummary, formatRange } from "./model";
import "./connections.css";

/** `detail` is absent while the job is not downloading. */
export function Connections(props: { detail: JobView | undefined; sizeBase: SizeBase }) {
  const connections = () => props.detail?.connections ?? [];
  const count = () => connections().length;
  const inFileOrder = () => [...connections()].sort((left, right) => (left.remaining[0] ?? 0) - (right.remaining[0] ?? 0));
  return (
    <Show when={count() > 0} fallback={<p class="detail-muted">{message("detail-connections-empty")}</p>}>
      <p class="detail-muted numeric">{connectionSummary(connections(), props.detail ?? {})}</p>
      <div class="connections">
        <table class="detail-table connections-table">
          <thead>
            <tr>
              <th scope="col" class="col-host">
                {message("detail-connections-host")}
              </th>
              <th scope="col" class="col-range">
                {message("detail-connections-still-to-fetch")}
              </th>
              <th scope="col" class="col-speed end">
                {message("detail-connections-speed")}
              </th>
              <th scope="col" class="col-status">
                {message("detail-connections-status")}
              </th>
              <th scope="col" class="col-retries end">
                {message("detail-connections-retries")}
              </th>
            </tr>
          </thead>
          <tbody>
            <Index each={inFileOrder()}>
              {(connection) => (
                <tr title={rowLabel(connection(), props.sizeBase)} aria-label={rowLabel(connection(), props.sizeBase)}>
                  <td class="col-host">
                    <span class="host">
                      <span class="host-head">{splitHost(connection().host ?? "").head}</span>
                      <span class="host-tail">{splitHost(connection().host ?? "").tail}</span>
                    </span>
                  </td>
                  <td class="numeric col-range">{formatRange(connection().remaining[0] ?? 0, connection().remaining[1] ?? 0, props.sizeBase)}</td>
                  <td class="numeric col-speed end">{formatSpeed(connection().bytesPerSecond, props.sizeBase)}</td>
                  <td class="col-status">{connectionStatus(connection())}</td>
                  <td class="numeric col-retries end">{connection().retries}</td>
                </tr>
              )}
            </Index>
          </tbody>
        </table>
      </div>
    </Show>
  );
}
