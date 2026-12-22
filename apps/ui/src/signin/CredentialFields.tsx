import { createUniqueId, type JSX, Show } from "solid-js";

import { FieldMessage } from "../components";
import { isComposingKey } from "../components/composition";
import { SecretInput } from "../request/SecretInput";
import "../request/request.css";
import type { CredentialKind } from "./ask";
import type { CredentialDraft } from "./credentialDraft";
import type { CredentialRefusal } from "./credentialRefusal";

export interface CredentialFieldsProps {
  kind: CredentialKind;
  draft: CredentialDraft;
  /** The refusal to show under its field. */
  refusal?: CredentialRefusal | undefined;
  /** Enter in a field, unless an input method is composing. */
  onSubmit: () => void;
  onEdit: (change: Partial<CredentialDraft>) => void;
}

interface FieldProps {
  id: string;
  label: string;
  value: string;
  message: string | undefined;
  onInput: (text: string) => void;
}

const messageIdOf = (id: string) => `${id}-message`;

/** The user name: plain text, never offered to the browser's form store. */
function UserNameField(props: FieldProps): JSX.Element {
  return (
    <div class="bw-field">
      <label for={props.id}>{props.label}</label>
      <input
        id={props.id}
        class="bw-input"
        autocomplete="off"
        spellcheck={false}
        autocapitalize="off"
        autofocus
        value={props.value}
        aria-invalid={props.message !== undefined}
        aria-describedby={props.message === undefined ? undefined : messageIdOf(props.id)}
        onInput={(event) => props.onInput(event.currentTarget.value)}
      />
      <Show when={props.message}>{(text) => <FieldMessage id={messageIdOf(props.id)} severity="danger" text={text()} />}</Show>
    </div>
  );
}

/** A password or token: masked until shown with its own button (DESIGN §4.6), and not offered for saving. */
function SecretField(props: FieldProps & { isFirst?: boolean }): JSX.Element {
  return (
    <div class="bw-field">
      <label for={props.id}>{props.label}</label>
      <SecretInput
        id={props.id}
        label={props.label}
        autocomplete="new-password"
        isAutofocus={props.isFirst === true}
        value={props.value}
        isInvalid={props.message !== undefined}
        describedBy={props.message === undefined ? undefined : messageIdOf(props.id)}
        onInput={props.onInput}
      />
      <Show when={props.message}>{(text) => <FieldMessage id={messageIdOf(props.id)} severity="danger" text={text()} />}</Show>
    </div>
  );
}

/** What the person types to sign in: a user name and password, or a token. */
export function CredentialFields(props: CredentialFieldsProps): JSX.Element {
  const id = createUniqueId();
  const messageFor = (place: "userName" | "password" | "token") => (props.refusal?.place === place ? props.refusal.text : undefined);
  const submitOnEnter = (event: KeyboardEvent) => {
    const isInField = event.target instanceof HTMLInputElement;
    if (event.key === "Enter" && isInField && !isComposingKey(event)) {
      props.onSubmit();
    }
  };
  return (
    <div class="signin-fields" onKeyDown={submitOnEnter}>
      <Show
        when={props.kind === "password"}
        fallback={<SecretField isFirst id={`${id}-token`} label="Token" value={props.draft.token} message={messageFor("token")} onInput={(token) => props.onEdit({ token })} />}
      >
        <UserNameField id={`${id}-user-name`} label="User name" value={props.draft.userName} message={messageFor("userName")} onInput={(userName) => props.onEdit({ userName })} />
        <SecretField id={`${id}-password`} label="Password" value={props.draft.password} message={messageFor("password")} onInput={(password) => props.onEdit({ password })} />
      </Show>
    </div>
  );
}
