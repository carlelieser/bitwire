// The Request tab: the options the job's requests carry, read-only (FEATURES §5
// "Detail pane", Request).

import { createEffect, For, on, Show } from "solid-js";

import { Button, InlineAlert } from "../components";
import { message } from "../i18n";
import type { EngineApi } from "../engine/rpc.gen";
import { failureReason } from "../request/credentials";
import type { Row } from "../jobs/table";
import { copier } from "./copy";
import { createVisibility } from "./live";
import { requestRows, requestText } from "./requestModel";
import { LastResponse } from "./LastResponse";
import { createRequest } from "./requestLive";
import "./request.css";

export interface RequestTabProps {
  api: EngineApi;
  row: Row;
  /** The engine answers; options that could not be read are read again when it returns. */
  isConnected: boolean;
  /** Opens the editor on the job. */
  onEdit: () => void;
}

const copyText = copier();

export function RequestTab(props: RequestTabProps) {
  let tab!: HTMLDivElement;
  const job = () => props.row.job;
  const live = createRequest(props.api, () => props.row, { isVisible: createVisibility(), isConnected: () => props.isConnected });
  /** What is shown is what the last read answered: none of it beside an alert that says that read failed. */
  const rows = () => {
    const request = live.request();
    return request === undefined || live.failure() !== undefined ? [] : requestRows(job(), request);
  };
  /** A finished download can't be edited, and an edit needs the engine. */
  const canEdit = () => job().state !== "complete" && props.isConnected;
  const isLoading = () => !live.isLoaded() && live.failure() === undefined;
  createEffect(on(live.recoveries, () => settleFocus(tab), { defer: true }));
  return (
    <div ref={tab} class="request-tab" tabIndex={-1} aria-busy={isLoading()}>
      <Show when={live.failure()}>
        <InlineAlert severity="danger" action={{ label: message("detail-request-retry"), onClick: live.retry, isBusy: live.isRetrying() }}>
          <Show when={live.failureRun()} keyed>
            {(_run) => <span>{message("detail-request-load-failed", { reason: failureReason(live.failure()) })}</span>}
          </Show>
        </InlineAlert>
      </Show>
      <Show when={isLoading()}>
        <p class="detail-muted">{message("detail-request-loading")}</p>
      </Show>
      <Show when={rows().length > 0}>
        <dl class="detail-list request-tab-list">
          <For each={rows()}>
            {(row) => (
              <>
                <dt>{row.label}</dt>
                <dd classList={{ "request-tab-mono": row.isMonospace }}>
                  {row.text}
                  <Show when={row.note}>{(note) => <span class="request-tab-note">{note()}</span>}</Show>
                </dd>
              </>
            )}
          </For>
        </dl>
      </Show>
      <Show when={live.failure() === undefined ? live.request()?.lastResponse : undefined}>
        {(response) => <LastResponse response={response()} />}
      </Show>
      <Show when={rows().length > 0 || canEdit()}>
        <div class="request-tab-actions">
          <Show when={rows().length > 0}>
            <Button onClick={() => void copyText(requestText(rows()), "request")}>{message("detail-request-copy")}</Button>
          </Show>
          <Show when={canEdit()}>
            <Button onClick={props.onEdit}>{message("detail-request-edit")}</Button>
          </Show>
        </div>
      </Show>
    </div>
  );
}

/** The alert's Retry went with the failure, and the focus with it; the tab's content takes it, unless the person has put it elsewhere. */
function settleFocus(tab: HTMLElement): void {
  const active = document.activeElement;
  if (active === document.body || active === null) {
    tab.focus();
  }
}
