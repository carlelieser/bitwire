import { createEffect, createMemo, createUniqueId, type JSX, Show } from "solid-js";

import { Button, InlineAlert, Sheet, SheetDescription } from "../components";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { type Ask, askOf } from "./ask";
import { CredentialFields } from "./CredentialFields";
import { createSignInForm } from "./signInForm";
import { KindChoice, Receiver, UnencryptedChoice, Warnings } from "./SignInParts";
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
  const gateId = createUniqueId();
  const refusalId = createUniqueId();
  const isGated = () => props.ask.isUnencrypted && !form.isAllowed();
  const footer = (
    <>
      <Button onClick={() => props.onClose()}>Cancel</Button>
      <Button variant="primary" disabled={!form.canSend()} describedBy={isGated() ? gateId : undefined} onClick={() => void form.send()}>
        Sign in
      </Button>
    </>
  );
  return (
    <Sheet title="Sign in" width={480} isOpen={true} onClose={() => props.onClose()} footer={footer}>
      <SheetDescription>
        <Receiver ask={props.ask} />
        <Warnings ask={props.ask} />
      </SheetDescription>
      <KindChoice ask={props.ask} kind={form.kind()} onChange={form.choose} />
      <CredentialFields editor={form} />
      <Show when={props.ask.isUnencrypted}>
        <UnencryptedChoice form={form} gateId={gateId} refusalId={refusalId} />
      </Show>
      <Show when={form.refusal()?.place === undefined ? form.refusal() : undefined}>{(found) => <InlineAlert severity="danger">{found().text}</InlineAlert>}</Show>
    </Sheet>
  );
}
