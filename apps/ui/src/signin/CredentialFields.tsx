import { createUniqueId, type JSX, Show } from "solid-js";

import { FieldMessage } from "../components";
import { isComposingKey } from "../components/composition";
import { SecretInput } from "../request/SecretInput";
import "../request/request.css";
import type { CredentialKind } from "./ask";
import type { CredentialDraft } from "./credentialDraft";
import type { CredentialRefusal } from "./credentialRefusal";

/** What the fields show and change: the kind asked for, what is typed, and what the engine refused. */
export interface CredentialEditor {
  kind: () => CredentialKind;
  draft: () => CredentialDraft;
  refusal: () => CredentialRefusal | undefined;
  edit: (change: Partial<CredentialDraft>) => void;
  /** Enter in a field, unless an input method is composing. */
  send: () => void;
}

type Part = keyof CredentialDraft;

const LABELS: Readonly<Record<Part, string>> = { userName: "User name", password: "Password", token: "Token" };

interface FieldProps {
  id: string;
  part: Part;
  editor: CredentialEditor;
}

const messageIdOf = (id: string) => `${id}-message`;
const messageOf = (props: FieldProps) => {
  const refusal = props.editor.refusal();
  return refusal?.place === props.part ? refusal.text : undefined;
};

/** The user name: plain text, never offered to the browser's form store. */
function UserNameField(props: FieldProps): JSX.Element {
  return (
    <div class="bw-field">
      <label for={props.id}>{LABELS.userName}</label>
      <input
        id={props.id}
        class="bw-input"
        autocomplete="off"
        spellcheck={false}
        autocapitalize="off"
        autofocus
        value={props.editor.draft().userName}
        aria-invalid={messageOf(props) !== undefined}
        aria-describedby={messageOf(props) === undefined ? undefined : messageIdOf(props.id)}
        onInput={(event) => props.editor.edit({ userName: event.currentTarget.value })}
      />
      <Show when={messageOf(props)}>{(text) => <FieldMessage id={messageIdOf(props.id)} severity="danger" text={text()} />}</Show>
    </div>
  );
}

/** A password or token: masked until shown with its own button (DESIGN §4.6), and not offered for saving. */
function SecretField(props: FieldProps): JSX.Element {
  return (
    <div class="bw-field">
      <label for={props.id}>{LABELS[props.part]}</label>
      <SecretInput
        id={props.id}
        label={LABELS[props.part]}
        autocomplete="new-password"
        isAutofocus={props.part === "token"}
        value={props.editor.draft()[props.part]}
        isInvalid={messageOf(props) !== undefined}
        describedBy={messageOf(props) === undefined ? undefined : messageIdOf(props.id)}
        onInput={(text) => props.editor.edit({ [props.part]: text })}
      />
      <Show when={messageOf(props)}>{(text) => <FieldMessage id={messageIdOf(props.id)} severity="danger" text={text()} />}</Show>
    </div>
  );
}

/** What the person types to sign in: a user name and password, or a token. */
export function CredentialFields(props: { editor: CredentialEditor }): JSX.Element {
  const id = createUniqueId();
  const submitOnEnter = (event: KeyboardEvent) => {
    const isInField = event.target instanceof HTMLInputElement;
    if (event.key === "Enter" && isInField && !isComposingKey(event)) {
      props.editor.send();
    }
  };
  return (
    <div class="signin-fields" onKeyDown={submitOnEnter}>
      <Show when={props.editor.kind() === "password"} fallback={<SecretField id={`${id}-token`} part="token" editor={props.editor} />}>
        <UserNameField id={`${id}-user-name`} part="userName" editor={props.editor} />
        <SecretField id={`${id}-password`} part="password" editor={props.editor} />
      </Show>
    </div>
  );
}
