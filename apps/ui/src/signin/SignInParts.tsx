// The parts of the sign-in sheet that say who receives the sign-in, what the
// server called it, what to beware of, and which kind to give.

import { type JSX, Show } from "solid-js";

import { Checkbox, FieldMessage, InlineAlert, SegmentedControl } from "../components";
import type { Ask, CredentialKind } from "./ask";
import type { SignInForm } from "./signInForm";

/** Who receives the sign-in, which is always the link's own site, then who asked when that is its https upgrade. */
export function Receiver(props: { ask: Ask }): JSX.Element {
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

/** The words of the add dialog's sign-in for an `http` link, and of its box. */
export const UNENCRYPTED_WARNING = "This link uses http, so anyone on the network could read the sign-in. It is sent only if you allow it.";
export const ALLOW_UNENCRYPTED = "Allow sending it unencrypted";

/** The warning about an unencrypted link. */
export function Warnings(props: { ask: Ask }): JSX.Element {
  return (
    <Show when={props.ask.isUnencrypted}>
      <InlineAlert severity="warning">{UNENCRYPTED_WARNING}</InlineAlert>
    </Show>
  );
}

/** The box an `http` link's sign-in waits on, and why **Sign in** is off without it. */
export function UnencryptedChoice(props: { form: SignInForm; gateId: string; refusalId: string }): JSX.Element {
  const refusal = () => {
    const found = props.form.refusal();
    return found?.place === "unencrypted" ? found.text : undefined;
  };
  return (
    <div class="bw-field">
      <Checkbox label={ALLOW_UNENCRYPTED} isChecked={props.form.isAllowed()} onChange={props.form.allow} />
      <Show when={!props.form.isAllowed()}>
        <FieldMessage id={props.gateId} severity="info" text={`Sign in stays off until “${ALLOW_UNENCRYPTED}” is on.`} />
      </Show>
      <Show when={refusal()}>{(text) => <FieldMessage id={props.refusalId} severity="danger" text={text()} />}</Show>
    </div>
  );
}

const KIND_LABELS: Readonly<Record<CredentialKind, string>> = { password: "User name and password", token: "Bearer token" };

/** The kinds the server offered, to choose from when it offered both. */
export function KindChoice(props: { ask: Ask; kind: CredentialKind; onChange: (kind: CredentialKind) => void }): JSX.Element {
  return (
    <Show when={props.ask.kinds.length > 1}>
      <div class="signin-kind">
        <SegmentedControl label="Sign in with" value={props.kind} options={props.ask.kinds.map((value) => ({ value, label: KIND_LABELS[value] }))} onChange={props.onChange} />
      </div>
    </Show>
  );
}

