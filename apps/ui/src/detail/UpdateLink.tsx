import { createSignal } from "solid-js";

import { parseInputs } from "../add/model";
import { reasonOf } from "../engine/errors";
import { Button, FieldMessage, Sheet } from "../components";
import { message } from "../i18n";
import { isComposingKey } from "../components/composition";
import type { EngineApi } from "../engine/rpc.gen";

export interface UpdateLinkProps {
  api: EngineApi;
  jobId: string;
  onClose: () => void;
}

/** Gives a failed job a working link; what it already downloaded stays. */
export function UpdateLink(props: UpdateLinkProps) {
  const [link, setLink] = createSignal("");
  const [failure, setFailure] = createSignal<string>();
  const [isSending, setSending] = createSignal(false);
  const canSend = () => parseInputs(link()).inputs.length === 1 && !isSending();
  const send = async () => {
    if (!canSend()) {
      return;
    }
    setSending(true);
    try {
      await props.api.jobRefreshSource({ id: props.jobId, input: link().trim() });
      props.onClose();
    } catch (error: unknown) {
      setFailure(reasonOf(error));
    } finally {
      setSending(false);
    }
  };
  const footer = (
    <>
      <Button onClick={() => props.onClose()}>{message("add-cancel")}</Button>
      <Button variant="primary" disabled={!canSend()} onClick={() => void send()}>
        {message("detail-update-link")}
      </Button>
    </>
  );
  return (
    <Sheet title={message("detail-update-link-title")} isOpen={true} onClose={() => props.onClose()} footer={footer}>
      <div class="bw-field">
        <label for="update-link">{message("detail-new-link-label")}</label>
        <input
          id="update-link"
          class="bw-input"
          spellcheck={false}
          autofocus
          value={link()}
          aria-invalid={failure() !== undefined}
          aria-describedby="update-link-message"
          onInput={(event) => {
            setLink(event.currentTarget.value);
            setFailure(undefined);
          }}
          onKeyDown={(event) => event.key === "Enter" && !isComposingKey(event) && void send()}
        />
        <FieldMessage id="update-link-message" severity={failure() === undefined ? "info" : "danger"} text={failure() ?? message("detail-update-link-keep")} />
      </div>
    </Sheet>
  );
}
