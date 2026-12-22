import { type JSX, Show } from "solid-js";

import { FieldMessage } from "../components";
import { isComposingKey } from "../components/composition";
import type { CredentialKind } from "./ask";
import type { CredentialDraft } from "./credentialDraft";
import type { CredentialRefusal } from "./credentialRefusal";

export interface CredentialFieldsProps {
  kind: CredentialKind;
  draft: CredentialDraft;
  /** The refusal to show under its field. */
  refusal?: CredentialRefusal | undefined;
  /** Prefix of the ids, so two sets of fields can share a page. */
  idPrefix: string;
  /** Enter in a field, unless an input method is composing. */
  onSubmit: () => void;
  onEdit: (change: Partial<CredentialDraft>) => void;
}

interface FieldProps {
  id: string;
  label: string;
  type: "text" | "password";
  autocomplete: string;
  value: string;
  message: string | undefined;
  isFirst?: boolean;
  onInput: (text: string) => void;
  onSubmit: () => void;
}

/** One credential field: a secret is masked and never offered to the browser's password store. */
function Field(props: FieldProps): JSX.Element {
  const messageId = () => `${props.id}-message`;
  return (
    <div class="bw-field">
      <label for={props.id}>{props.label}</label>
      <input
        id={props.id}
        class="bw-input"
        type={props.type}
        autocomplete={props.autocomplete}
        spellcheck={false}
        autocapitalize="off"
        autofocus={props.isFirst === true}
        value={props.value}
        aria-invalid={props.message !== undefined}
        aria-describedby={props.message === undefined ? undefined : messageId()}
        onInput={(event) => props.onInput(event.currentTarget.value)}
        onKeyDown={(event) => event.key === "Enter" && !isComposingKey(event) && props.onSubmit()}
      />
      <Show when={props.message}>{(text) => <FieldMessage id={messageId()} severity="danger" text={text()} />}</Show>
    </div>
  );
}

/** What the person types to sign in: a user name and password, or a token. */
export function CredentialFields(props: CredentialFieldsProps): JSX.Element {
  const messageFor = (place: "userName" | "password" | "token") => (props.refusal?.place === place ? props.refusal.text : undefined);
  return (
    <Show
      when={props.kind === "password"}
      fallback={
        <Field
          isFirst
          id={`${props.idPrefix}-token`}
          label="Token"
          type="password"
          autocomplete="off"
          value={props.draft.token}
          message={messageFor("token")}
          onInput={(token) => props.onEdit({ token })}
          onSubmit={props.onSubmit}
        />
      }
    >
      <Field
        isFirst
        id={`${props.idPrefix}-user-name`}
        label="User name"
        type="text"
        autocomplete="off"
        value={props.draft.userName}
        message={messageFor("userName")}
        onInput={(userName) => props.onEdit({ userName })}
        onSubmit={props.onSubmit}
      />
      <Field
        id={`${props.idPrefix}-password`}
        label="Password"
        type="password"
        autocomplete="new-password"
        value={props.draft.password}
        message={messageFor("password")}
        onInput={(password) => props.onEdit({ password })}
        onSubmit={props.onSubmit}
      />
    </Show>
  );
}
