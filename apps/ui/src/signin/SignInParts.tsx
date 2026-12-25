import { type JSX, Show } from "solid-js";

import { FieldMessage, InlineAlert } from "../components";
import { ALLOW_UNENCRYPTED, UNENCRYPTED_WARNING } from "../request/signIn";
import type { Ask } from "./ask";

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

export function Warnings(props: { ask: Ask; id: string }): JSX.Element {
  return (
    <Show when={props.ask.isUnencrypted}>
      <div id={props.id}>
        <InlineAlert severity="warning">{UNENCRYPTED_WARNING}</InlineAlert>
      </div>
    </Show>
  );
}

export function GateMessage(props: { id: string; isShown: boolean }): JSX.Element {
  return (
    <Show when={props.isShown}>
      <FieldMessage id={props.id} severity="info" text={`Sign in stays off until “${ALLOW_UNENCRYPTED}” is on.`} />
    </Show>
  );
}
