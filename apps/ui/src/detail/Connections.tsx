import { Index, Show } from "solid-js";

import type { ConnectionView } from "../engine/rpc.gen";
import { formatSpeed, type SizeBase } from "../jobs/format";
import { connectionStatus, formatRange } from "./model";

export function Connections(props: { connections: readonly ConnectionView[]; sizeBase: SizeBase }) {
  const count = () => props.connections.length;
  const inFileOrder = () => [...props.connections].sort((left, right) => (left.remaining[0] ?? 0) - (right.remaining[0] ?? 0));
  return (
    <Show when={count() > 0} fallback={<p class="detail-muted">No open connections. Connections open while the download is active.</p>}>
      <p class="detail-muted numeric">{count() === 1 ? "1 connection" : `${count()} connections`}</p>
      <table class="detail-table">
        <thead>
          <tr>
            <th scope="col">Host</th>
            <th scope="col">Still to fetch</th>
            <th scope="col" class="end">
              Speed
            </th>
            <th scope="col">Status</th>
            <th scope="col" class="end">
              Retries
            </th>
          </tr>
        </thead>
        <tbody>
          <Index each={inFileOrder()}>
            {(connection) => (
              <tr>
                <td>{connection().host ?? ""}</td>
                <td class="numeric">{formatRange(connection().remaining[0] ?? 0, connection().remaining[1] ?? 0, props.sizeBase)}</td>
                <td class="numeric end">{formatSpeed(connection().bytesPerSecond, props.sizeBase)}</td>
                <td>{connectionStatus(connection())}</td>
                <td class="numeric end">{connection().retries}</td>
              </tr>
            )}
          </Index>
        </tbody>
      </table>
    </Show>
  );
}
