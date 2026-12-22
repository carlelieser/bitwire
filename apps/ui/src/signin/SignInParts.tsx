// The parts of the sign-in sheet that say who receives the sign-in, what the
// server called it, what to beware of, and which kind to give.

import { type JSX, Show } from "solid-js";

import { InlineAlert, SegmentedControl } from "../components";
import type { Ask, CredentialKind } from "./ask";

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

/** The warning about an unencrypted link. */
export function Warnings(props: { ask: Ask }): JSX.Element {
  return (
    <Show when={props.ask.isUnencrypted}>
      <InlineAlert severity="warning">This link isn't encrypted. Anyone on the network could read a sign-in sent to it.</InlineAlert>
    </Show>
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

