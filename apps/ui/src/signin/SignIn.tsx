import { createEffect, createMemo, createUniqueId, type JSX, Show } from "solid-js";

import { Button, InlineAlert, Sheet, SheetDescription } from "../components";
import { endSentence } from "../engine/errors";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { type Ask, askOf } from "./ask";
import { CredentialFields } from "./CredentialFields";
import { createSignInForm, type SignInForm } from "./signInForm";
import { KindChoice, Receiver, UnencryptedChoice, Warnings } from "./SignInParts";
import "./signin.css";

export interface SignInProps {
  api: EngineApi;
  job: JobView;
  /** `isSaved`: the credentials were saved, whether or not the download restarted. */
  onClose: (isSaved: boolean) => void;
}

/** Asks for the credentials a failed download's server wants, saves them, and tries the download again. */
export function SignIn(props: SignInProps): JSX.Element {
  const isOffered = createMemo(() => askOf(props.job.error, props.job.input) !== undefined);
  // The job moved on (retried elsewhere): the sheet goes with the failure it answered.
  createEffect(() => !isOffered() && props.onClose(false));
  return <Show when={isOffered() ? askOf(props.job.error, props.job.input) : undefined}>{(ask) => <SignInSheet {...props} ask={ask()} />}</Show>;
}

/** What the person gives: the kind, the fields, and the box an `http` link needs. */
function Entry(props: { ask: Ask; form: SignInForm; gateId: string }): JSX.Element {
  const refusalId = createUniqueId();
  return (
    <>
      <KindChoice ask={props.ask} kind={props.form.kind()} onChange={props.form.choose} />
      <CredentialFields editor={props.form} />
      <Show when={props.ask.isUnencrypted}>
        <UnencryptedChoice form={props.form} gateId={props.gateId} refusalId={refusalId} />
      </Show>
    </>
  );
}

function SignInSheet(props: SignInProps & { ask: Ask }): JSX.Element {
  const form = createSignInForm(props);
  const gateId = createUniqueId();
  const isSaved = () => form.notRestarted() !== undefined;
  const isGated = () => props.ask.isUnencrypted && !form.isAllowed() && !isSaved();
  const close = () => props.onClose(isSaved());
  const footer = (
    <>
      <Button onClick={close}>{isSaved() ? "Close" : "Cancel"}</Button>
      <Button variant="primary" disabled={!form.canSend()} describedBy={isGated() ? gateId : undefined} onClick={() => void form.send()}>
        {isSaved() ? "Retry" : "Sign in"}
      </Button>
    </>
  );
  return (
    <Sheet title="Sign in" width={480} isOpen={true} onClose={close} footer={footer}>
      <Show when={form.refusal()?.place === undefined ? form.refusal() : undefined}>{(found) => <InlineAlert severity="danger">{found().text}</InlineAlert>}</Show>
      <Show when={form.isChanged()}>
        <InlineAlert severity="warning">{REQUEST_CHANGED}</InlineAlert>
      </Show>
      <Show when={form.notRestarted()}>{(reason) => <InlineAlert severity="danger">{notRestartedText(reason())}</InlineAlert>}</Show>
      <SheetDescription>
        <Receiver ask={props.ask} />
        <Warnings ask={props.ask} />
      </SheetDescription>
      <Show when={!isSaved()}>
        <Entry ask={props.ask} form={form} gateId={gateId} />
      </Show>
    </Sheet>
  );
}

const REQUEST_CHANGED = "The site's request for a sign-in changed, so Bitwire cleared the password and token. Check who receives it, then type them again.";

const notRestartedText = (reason: string) => `The sign-in is saved, but the download wasn't restarted: ${endSentence(reason)} Retry tries it again.`;
