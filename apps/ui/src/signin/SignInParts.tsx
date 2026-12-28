import { type JSX, Show } from "solid-js";

import { FieldMessage, InlineAlert, Prose } from "../components";
import { message, sentence } from "../i18n";
import { allowUnencrypted, unencryptedWarning } from "../request/signIn";
import type { Ask } from "./ask";

export function Receiver(props: { ask: Ask }): JSX.Element {
  return (
    <>
      <p class="signin-line"><Prose text={sentence("signin-will-send-to", { receiver: props.ask.receiver })} /></p>
      <Show when={props.ask.upgradedTo}>
        {(asker) => (
          <p class="signin-line">
            <Prose text={sentence("signin-upgraded", { asker: asker() })} />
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
          <span>{message("signin-realm")}</span>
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
        <InlineAlert severity="warning">{unencryptedWarning()}</InlineAlert>
      </div>
    </Show>
  );
}

export function GateMessage(props: { id: string; isShown: boolean }): JSX.Element {
  return (
    <Show when={props.isShown}>
      <FieldMessage id={props.id} severity="info" text={sentence("signin-gate", { label: allowUnencrypted() })} />
    </Show>
  );
}
