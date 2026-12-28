// The Integrity tab: what the file must match and whether it does.

import { Index, Show } from "solid-js";

import { Button } from "../components";
import { message } from "../i18n";
import { createClock } from "../jobs/hooks";
import { verifiedPercent } from "../jobs/progress";
import type { Row } from "../jobs/table";
import { hasServerChecksum, type IntegrityRow, integrityRows, serverChecksumNote, shortDigest, type Verifying } from "./checksumRows";
import { copier } from "./copy";

export interface IntegrityProps {
  row: Row;
  isDisabled: boolean;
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
      <Show when={rows().length > 0} fallback={<p class="detail-muted">{message("detail-integrity-empty")}</p>}>
        <div class="integrity-scroll">
          <table class="detail-table integrity-table">
            <thead>
              <tr>
                <th scope="col">{message("detail-integrity-algorithm")}</th>
                <th scope="col">{message("detail-integrity-expected")}</th>
                <th scope="col">{message("detail-integrity-origin")}</th>
                <th scope="col">{message("detail-integrity-status")}</th>
              </tr>
            </thead>
            <tbody>
              <Index each={rows()}>{(row) => <ChecksumRow row={row()} />}</Index>
            </tbody>
          </table>
        </div>
        <Show when={hasServerChecksum(job())}>
          <p class="detail-muted integrity-note">{serverChecksumNote()}</p>
        </Show>
      </Show>
      <Show when={canAdd()}>
        <div>
          <Button onClick={props.onAdd}>{message("detail-integrity-add")}</Button>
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
          <span class="integrity-weak" title={message("detail-integrity-weak-title")}>
            {message("detail-integrity-weak")}
          </span>
        </Show>
      </td>
      <td>
        <Digest hex={props.row.expected} class="integrity-digest" />
        <button type="button" class="bw-link-button" aria-label={message("detail-integrity-copy-label", { algorithm: props.row.algorithm })} onClick={() => void copyText(props.row.expected, "checksum")}>
          {message("detail-integrity-copy")}
        </button>
      </td>
      <td>{props.row.origin}</td>
      <td>
        <span title={props.row.statusTitle}>{props.row.status}</span>
        <Show when={props.row.reason}>{(reason) => <span class="integrity-reason">{reason()}</span>}</Show>
        <Show when={props.row.computed}>
          {(computed) => (
            <span class="integrity-computed">
              {message("detail-integrity-computed")} <Digest hex={computed()} />
            </span>
          )}
        </Show>
      </td>
    </tr>
  );
}

function Digest(props: { hex: string; class?: string }) {
  return (
    <code class={props.class} title={props.hex}>
      <span aria-hidden="true">{shortDigest(props.hex)}</span>
      <span class="integrity-full">{props.hex}</span>
    </code>
  );
}
