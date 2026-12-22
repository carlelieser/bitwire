import { createEffect, createMemo, createUniqueId, type JSX, Show } from "solid-js";

import { Button, Checkbox, FieldMessage, InlineAlert, SegmentedControl, Sheet } from "../components";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { type Ask, askOf, type CredentialKind } from "./ask";
import { CredentialFields } from "./CredentialFields";
import { createSignInForm } from "./signInForm";
import "./signin.css";

export interface SignInProps {
  api: EngineApi;
  job: JobView;
  onClose: () => void;
}

/** Who receives the sign-in, which is always the link's own site, then who asked when that is its https upgrade. */
function Receiver(props: { ask: Ask }): JSX.Element {
  return (
    <>
      <p class="signin-line">
        Bitwire will send this to <bdi class="signin-site">{props.ask.receiver}</bdi>.
      </p>
      <Show when={props.ask.upgradedTo}>
        {(asker) => (
          <p class="signin-line">
            <bdi>{asker()}</bdi> asked for it: the same site over https.
          </p>
        )}
      </Show>
      <Realm ask={props.ask} />
    </>
  );
}

/** The server's own words, on a muted line of their own, labelled as the site's and boxed apart from the sheet's text. */
function Realm(props: { ask: Ask }): JSX.Element {
  return (
    <Show when={props.ask.realm}>
      {(realm) => (
        <p class="signin-realm">
          <span>The site calls this:</span>
          <code class="signin-realm-text">
            <bdi>{realm()}</bdi>
          </code>
        </p>
      )}
    </Show>
  );
}

/** The warning about an unencrypted link. */
function Warnings(props: { ask: Ask }): JSX.Element {
  return (
    <Show when={props.ask.isUnencrypted}>
      <InlineAlert severity="warning">This link isn't encrypted. Anyone on the network could read a sign-in sent to it.</InlineAlert>
    </Show>
  );
}

const KIND_LABELS: Readonly<Record<CredentialKind, string>> = { password: "User name and password", token: "Bearer token" };

/** The kinds the server offered, to choose from when it offered both. */
function KindChoice(props: { ask: Ask; kind: CredentialKind; onChange: (kind: CredentialKind) => void }): JSX.Element {
  return (
    <Show when={props.ask.kinds.length > 1}>
      <div class="signin-kind">
        <SegmentedControl label="Sign in with" value={props.kind} options={props.ask.kinds.map((value) => ({ value, label: KIND_LABELS[value] }))} onChange={props.onChange} />
      </div>
    </Show>
  );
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
