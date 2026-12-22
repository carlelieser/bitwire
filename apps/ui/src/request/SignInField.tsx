// The sign-in of the Advanced section (FEATURES §5 "Advanced"): a user name and
// password or a token, kept out of the page once saved. A saved one shows only
// that it is set, and is replaced or removed; nothing typed sends nothing.

import { createUniqueId, For, Show } from "solid-js";

import { Checkbox, FieldMessage, SegmentedControl } from "../components";
import { isComposingKey } from "../components/composition";
import type { CredentialsScheme, CredentialsView } from "../engine/rpc.gen";
import { describedBy } from "./describe";
import type { RequestFieldsProps } from "./fieldProps";
import { SavedChoice } from "./SavedChoice";
import { SecretInput } from "./SecretInput";
import {
  ALLOW_UNENCRYPTED,
  ALLOWED_UNENCRYPTED,
  hasLinkLogin,
  isLoginSentUnencrypted,
  isUnencrypted,
  LINK_LOGIN_NOTE,
  LINK_LOGIN_UNENCRYPTED_NOTE,
  replacementOf,
  SAVED_WORD,
  type SignInDraft,
  UNENCRYPTED_WARNING,
} from "./signIn";

const KINDS: readonly { value: CredentialsScheme; label: string }[] = [
  { value: "password", label: "User name and password" },
  { value: "bearer", label: "Bearer token" },
];


/** The messages that go with the fields, which each field names as its description while they show. */
interface Messages {
  refusal: string;
  /** The http warning, while it shows. */
  warning: string | undefined;
  /** The note about a login the link holds, while it shows. */
  note: string | undefined;
  /** The message that the link moved, while it shows. */
  moved: string | undefined;
}

/** What the field says once the job's link moved to another site than the one the sign-in was typed for. */
export function linkMovedText(origin: string): string {
  return `The link changed to ${origin}. Type the sign-in again to send it there.`;
}

interface FieldsProps extends RequestFieldsProps {
  value: SignInDraft;
  edit: (change: Partial<SignInDraft>) => void;
  messages: Messages;
  /** Whether the fields are a group of their own, named by their heading. */
  isGroup: boolean;
}

/** What describes a field: its refusal when it is the one refused, the http warning, and the note. */
function descriptionOf(messages: Messages, isInvalid: boolean): string | undefined {
  return describedBy(isInvalid ? messages.refusal : undefined, messages.warning, messages.note, messages.moved);
}

function UserNameInput(props: FieldsProps & { id: string; passwordId: string }) {
  const isInvalid = () => props.refusals.credentials?.signIn === "userName";
  /** Enter with no password yet goes to the password, not to a save that could only send half a sign-in. */
  const onKeyDown = (event: KeyboardEvent) => {
    if (event.key === "Enter" && !isComposingKey(event) && props.value.password === "") {
      event.preventDefault();
      event.stopPropagation();
      document.getElementById(props.passwordId)?.focus();
    }
  };
  return (
    <div class="bw-field">
      <label for={props.id}>User name</label>
      <input
        id={props.id}
        class="bw-input request-mono"
        spellcheck={false}
        autocomplete="off"
        autofocus={props.isSignInFirst === true}
        aria-invalid={isInvalid()}
        aria-describedby={descriptionOf(props.messages, isInvalid())}
        value={props.value.userName}
        onKeyDown={onKeyDown}
        onInput={(event) => props.edit({ userName: event.currentTarget.value })}
      />
    </div>
  );
}

function SecretField(props: FieldsProps & { id: string; part: "password" | "token"; label: string }) {
  const isInvalid = () => props.refusals.credentials?.signIn === props.part;
  return (
    <div class="bw-field">
      <label for={props.id}>{props.label}</label>
      <SecretInput
        id={props.id}
        label={props.label}
        autocomplete="new-password"
        isAutofocus={props.isSignInFirst === true && props.part === "token"}
        value={props.value[props.part]}
        isInvalid={isInvalid()}
        describedBy={descriptionOf(props.messages, isInvalid())}
        onInput={(text) => props.edit({ [props.part]: text })}
      />
    </div>
  );
}

/** The http warning, unless the sheet around shows it, and the box that lets the sign-in cross. */
function HttpChoice(props: Omit<FieldsProps, "messages"> & { warningId: string }) {
  return (
    <>
      <Show when={props.httpWarningId === undefined}>
        <FieldMessage id={props.warningId} severity="warning" text={UNENCRYPTED_WARNING} />
      </Show>
      <Checkbox label={ALLOW_UNENCRYPTED} isChecked={props.value.allowUnencrypted} describedBy={props.warningId} onChange={(allowUnencrypted) => props.edit({ allowUnencrypted })} />
    </>
  );
}

function Fields(props: Omit<FieldsProps, "messages"> & { noteId: string | undefined }) {
  const id = createUniqueId();
  const isWarned = () => isUnencrypted(props.input) && !isLoginSentUnencrypted(props.input, props.value);
  const warningId = () => props.httpWarningId ?? `${id}-http`;
  const kinds = () => KINDS.filter((kind) => props.signInKinds?.includes(kind.value) ?? true);
  const messages = (): Messages => ({
    refusal: `${id}-message`,
    warning: isWarned() ? warningId() : undefined,
    note: props.noteId,
    moved: props.linkMovedTo === undefined ? undefined : `${id}-moved`,
  });
  const fields = () => ({ ...props, messages: messages() });
  return (
    <div
      class="request-signin"
      role={props.isGroup ? "group" : undefined}
      aria-labelledby={props.isGroup ? `${id}-heading` : undefined}
      onFocusOut={(event) => !event.currentTarget.contains(event.relatedTarget as Node | null) && props.onSignInDone?.()}
    >
      <span class="request-label" id={`${id}-heading`}>
        Sign-in
      </span>
      <Show when={kinds().length > 1}>
        <SegmentedControl label="Sign in with" value={props.value.scheme} options={kinds()} onChange={(scheme) => props.edit({ scheme })} />
      </Show>
      <Show
        when={props.value.scheme === "password"}
        fallback={<SecretField {...fields()} id={`${id}-token`} part="token" label="Token" />}
      >
        <UserNameInput {...fields()} id={`${id}-user`} passwordId={`${id}-password`} />
        <SecretField {...fields()} id={`${id}-password`} part="password" label="Password" />
      </Show>
      <Show when={isWarned()}>
        <HttpChoice {...props} warningId={warningId()} />
      </Show>
      <Show when={props.linkMovedTo}>{(origin) => <FieldMessage id={`${id}-moved`} severity="warning" text={linkMovedText(origin())} />}</Show>
      <Show when={props.refusals.credentials}>{(refusal) => <FieldMessage id={messages().refusal} severity="danger" text={refusal().text} />}</Show>
    </div>
  );
}

/** A saved sign-in as the fields it was typed in, each reading "Saved", for the person to replace or remove. */
function SavedFields(props: { saved: CredentialsView }) {
  const id = createUniqueId();
  const labels = props.saved.scheme === "bearer" ? ["Token"] : ["User name", "Password"];
  return (
    <div class="request-signin">
      <For each={labels}>
        {(label, index) => (
          <div class="bw-field">
            <label for={`${id}-${index()}`}>{label}</label>
            <input id={`${id}-${index()}`} class="bw-input request-mono" disabled={true} value={SAVED_WORD} />
          </div>
        )}
      </For>
      <Show when={props.saved.allowUnencrypted}>
        <FieldMessage id={`${id}-http`} severity="info" text={ALLOWED_UNENCRYPTED} />
      </Show>
    </div>
  );
}

export function SignInOption(props: RequestFieldsProps) {
  const noteId = createUniqueId();
  const hasNote = () => props.input !== undefined && hasLinkLogin(props.input);
  const value = () => (props.draft.signIn.kind === "set" ? props.draft.signIn.value : undefined);
  const edit = (change: Partial<SignInDraft>) => {
    props.onChange({ signIn: { kind: "set", value: { ...(value() ?? replacementOf(props.saved?.signIn)), ...change } } });
    props.onEdit("credentials");
  };
  return (
    <>
      <SavedChoice
        label="Sign-in"
        summary={props.saved?.signIn === undefined ? undefined : SAVED_WORD}
        preview={props.saved?.signIn === undefined ? undefined : <SavedFields saved={props.saved.signIn} />}
        kind={props.draft.signIn.kind}
        onKeep={() => props.onChange({ signIn: { kind: "keep" } })}
        onReplace={() => props.onChange({ signIn: { kind: "set", value: replacementOf(props.saved?.signIn) } })}
        onRemove={() => props.onChange({ signIn: { kind: "clear" } })}
      >
        <Show when={value()}>{(shown) => <Fields {...props} value={shown()} edit={edit} noteId={hasNote() ? noteId : undefined} isGroup={props.saved?.signIn === undefined} />}</Show>
      </SavedChoice>
      <Show when={hasNote()}>
        <Show when={isLoginSentUnencrypted(props.input, value())} fallback={<FieldMessage id={noteId} severity="info" text={LINK_LOGIN_NOTE} />}>
          <FieldMessage id={noteId} severity="warning" text={LINK_LOGIN_UNENCRYPTED_NOTE} />
        </Show>
      </Show>
    </>
  );
}
