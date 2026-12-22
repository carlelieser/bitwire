import { createEffect, createMemo, createUniqueId, type JSX, Show } from "solid-js";

import { Button, Checkbox, FieldMessage, InlineAlert, Sheet } from "../components";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { type Ask, askOf } from "./ask";
import { CredentialFields } from "./CredentialFields";
import { createSignInForm } from "./signInForm";
import { KindChoice, Receiver, Warnings } from "./SignInParts";
import "./signin.css";

export interface SignInProps {
  api: EngineApi;
  job: JobView;
  onClose: () => void;
}

/** Asks for the credentials a failed download's server wants, saves them, and tries the download again. */
export function SignIn(props: SignInProps): JSX.Element {
  const isOffered = createMemo(() => askOf(props.job.error, props.job.input) !== undefined);
  // The job moved on (retried elsewhere): the sheet goes with the failure it answered.
  createEffect(() => !isOffered() && props.onClose());
  return <Show when={isOffered() ? askOf(props.job.error, props.job.input) : undefined}>{(ask) => <SignInSheet {...props} ask={ask()} />}</Show>;
}

function SignInSheet(props: SignInProps & { ask: Ask }): JSX.Element {
  const form = createSignInForm(props);
  const unencryptedMessageId = createUniqueId();
  const footer = (
    <>
      <Button onClick={() => props.onClose()}>Cancel</Button>
      <Button variant="primary" disabled={!form.canSend()} onClick={() => void form.send()}>
        Sign in
      </Button>
    </>
  );
  return (
    <Sheet title="Sign in" width={480} isOpen={true} onClose={() => props.onClose()} footer={footer}>
      <Receiver ask={props.ask} />
      <Warnings ask={props.ask} />
      <KindChoice ask={props.ask} kind={form.kind()} onChange={form.choose} />
      <CredentialFields kind={form.kind()} draft={form.draft()} refusal={form.refusal()} onEdit={form.edit} onSubmit={() => void form.send()} />
      <Show when={props.ask.isUnencrypted}>
        <div class="bw-field">
          <Checkbox label="Send it without encryption" isChecked={form.isAllowed()} onChange={form.allow} />
          <Show when={form.refusal()?.place === "unencrypted" ? form.refusal() : undefined}>{(found) => <FieldMessage id={unencryptedMessageId} severity="danger" text={found().text} />}</Show>
        </div>
      </Show>
      <Show when={form.refusal()?.place === undefined ? form.refusal() : undefined}>{(found) => <InlineAlert severity="danger">{found().text}</InlineAlert>}</Show>
    </Sheet>
  );
}
