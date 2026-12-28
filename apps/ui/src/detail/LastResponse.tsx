// The Request tab's Last response disclosure: the status and headers the
// job's last probe was answered with (FEATURES §5 "Detail pane", Request).

import { createSignal, For, Show } from "solid-js";

import { Disclosure } from "../components";
import { message } from "../i18n";
import type { ProbeResponse } from "../engine/rpc.gen";
import { omittedText, responseLines, withheldText } from "./requestModel";

export function LastResponse(props: { response: ProbeResponse }) {
  const [isOpen, setOpen] = createSignal(false);
  return (
    <Disclosure title={message("detail-last-response")} isOpen={isOpen()} onToggle={setOpen}>
      <dl class="detail-list request-response">
        <dt>{message("detail-last-response-status")}</dt>
        <dd class="request-tab-mono">{props.response.status}</dd>
        <Show when={props.response.answeredBy}>
          {(site) => (
            <>
              <dt>{message("detail-last-response-answered-by")}</dt>
              <dd class="request-tab-mono">{site()}</dd>
            </>
          )}
        </Show>
        <For each={responseLines(props.response)}>
          {(line) => (
            <>
              <dt class="request-tab-mono">{line.name}</dt>
              <dd class="request-tab-mono">{line.text}</dd>
            </>
          )}
        </For>
      </dl>
      <Show when={withheldText(props.response)}>{(text) => <p class="detail-muted">{text()}</p>}</Show>
      <Show when={omittedText(props.response)}>{(text) => <p class="detail-muted">{text()}</p>}</Show>
    </Disclosure>
  );
}
