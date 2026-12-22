// The Integrity tab: what the file must match and whether it does.

import { Index, Show } from "solid-js";

import { Button } from "../components";
import { createClock } from "../jobs/hooks";
import { verifiedPercent } from "../jobs/progress";
import type { Row } from "../jobs/table";
import { hasServerChecksum, type IntegrityRow, integrityRows, SERVER_CHECKSUM_NOTE, shortDigest, type Verifying } from "./checksumRows";
import { copier } from "./copy";

export interface IntegrityProps {
  row: Row;
  /** The engine is away. */
  isDisabled: boolean;
  /** Opens the editor on the checksum. */
  onAdd: () => void;
}

const copyText = copier();

export function Integrity(props: IntegrityProps) {
  const job = () => props.row.job;
  const now = createClock();
  const rows = () => integrityRows(job(), { verifying: verifying(props.row), now: now() });
  /** A finished download can't be edited, and an edit needs the engine. */
  const canAdd = () => job().state !== "complete" && !props.isDisabled;
  return (
    <div class="detail-sections">
      <Show when={rows().length > 0} fallback={<p class="detail-muted">No checksum to verify against. Add one to confirm the file is intact.</p>}>
        <div class="integrity-scroll">
          <table class="detail-table integrity-table">
            <thead>
              <tr>
                <th scope="col">Algorithm</th>
                <th scope="col">Expected</th>
                <th scope="col">Origin</th>
                <th scope="col">Status</th>
              </tr>
            </thead>
            <tbody>
              <Index each={rows()}>{(row) => <ChecksumRow row={row()} />}</Index>
            </tbody>
          </table>
        </div>
        <Show when={hasServerChecksum(job())}>
          <p class="detail-muted integrity-note">{SERVER_CHECKSUM_NOTE}</p>
        </Show>
      </Show>
      <Show when={canAdd()}>
        <div>
          <Button onClick={props.onAdd}>Add checksum…</Button>
        </div>
      </Show>
    </div>
  );
}

function verifying(row: Row): Verifying {
  return row.job.state === "verifying" ? { isVerifying: true, percent: verifiedPercent(row) } : { isVerifying: false };
}

function ChecksumRow(props: { row: IntegrityRow }) {
  return (
    <tr classList={{ "integrity-mismatch": props.row.isMismatch }}>
      <td>
        {props.row.algorithm}
        <Show when={props.row.bytes}>{(bytes) => <span class="integrity-bytes">{bytes()}</span>}</Show>
        <Show when={props.row.isWeak}>
          <span class="integrity-weak" title="No longer resists deliberate tampering">
            Weak
          </span>
        </Show>
      </td>
      <td>
        <Digest hex={props.row.expected} class="integrity-digest" />
        <button type="button" class="bw-link-button" aria-label={`Copy ${props.row.algorithm} checksum`} onClick={() => void copyText(props.row.expected, "checksum")}>
          Copy
        </button>
      </td>
      <td>{props.row.origin}</td>
      <td>
        <span title={props.row.statusTitle}>{props.row.status}</span>
        <Show when={props.row.reason}>{(reason) => <span class="integrity-reason">{reason()}</span>}</Show>
        <Show when={props.row.computed}>
          {(computed) => (
            <span class="integrity-computed">
              Computed <Digest hex={computed()} />
            </span>
          )}
        </Show>
      </td>
    </tr>
  );
}

/** A digest drawn shortened, with the whole value in its tooltip and for screen readers. */
function Digest(props: { hex: string; class?: string }) {
  return (
    <code class={props.class} title={props.hex}>
      <span aria-hidden="true">{shortDigest(props.hex)}</span>
      <span class="integrity-full">{props.hex}</span>
    </code>
  );
}
