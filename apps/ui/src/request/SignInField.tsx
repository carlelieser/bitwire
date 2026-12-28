// A saved sign-in shows only that it is set; nothing typed sends nothing (FEATURES §5 "Advanced").

import { createUniqueId, For, Show } from "solid-js";

import { Checkbox, FieldMessage, SegmentedControl } from "../components";
import { message } from "../i18n";
import { isComposingKey } from "../components/composition";
import type { CredentialsScheme, CredentialsView } from "../engine/rpc.gen";
import { describedBy } from "./describe";
import type { RequestFieldsProps } from "./fieldProps";
import { SavedChoice } from "./SavedChoice";
import { SecretInput } from "./SecretInput";
import {
  allowUnencrypted,
  allowedUnencrypted,
  hasLinkLogin,
  isLoginSentUnencrypted,
  isUnencrypted,
  linkLoginNote,
  linkLoginUnencryptedNote,
  replacementOf,
  savedWord,
  type SignInDraft,
  unencryptedWarning,
} from "./signIn";

const KINDS: readonly { value: CredentialsScheme; label: string }[] = [
  { value: "password", label: message("request-sign-in-kind-password") },
  { value: "bearer", label: message("request-sign-in-kind-bearer") },
];


interface Messages {
  refusal: string;
  /** The http warning, while it shows. */
  warning: string | undefined;
  /** The note about a login the link holds, while it shows. */
  note: string | undefined;
  /** The message that the link moved, while it shows. */
  moved: string | undefined;
}

export function linkMovedText(origin: string): string {
  return message("request-link-changed", { origin });
}

interface FieldsProps extends RequestFieldsProps {
  value: SignInDraft;
  edit: (change: Partial<SignInDraft>) => void;
  messages: Messages;
  /** Whether the fields are a group of their own, named by their heading. */
  isGroup: boolean;
}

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
      <label for={props.id}>{message("request-user-name-label")}</label>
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

function HttpChoice(props: Omit<FieldsProps, "messages"> & { warningId: string }) {
  return (
    <>
      <Show when={props.httpWarningId === undefined}>
        <FieldMessage id={props.warningId} severity="warning" text={unencryptedWarning()} />
      </Show>
      <Checkbox label={allowUnencrypted()} isChecked={props.value.allowUnencrypted} describedBy={props.warningId} onChange={(allowUnencrypted) => props.edit({ allowUnencrypted })} />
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
        {message("request-sign-in")}
      </span>
      <Show when={kinds().length > 1}>
        <SegmentedControl label={message("request-sign-in-with")} value={props.value.scheme} options={kinds()} onChange={(scheme) => props.edit({ scheme })} />
      </Show>
      <Show
        when={props.value.scheme === "password"}
        fallback={<SecretField {...fields()} id={`${id}-token`} part="token" label={message("request-token-label")} />}
      >
        <UserNameInput {...fields()} id={`${id}-user`} passwordId={`${id}-password`} />
        <SecretField {...fields()} id={`${id}-password`} part="password" label={message("request-password-label")} />
      </Show>
      <Show when={isWarned()}>
        <HttpChoice {...props} warningId={warningId()} />
      </Show>
      <Show when={props.linkMovedTo}>{(origin) => <FieldMessage id={`${id}-moved`} severity="warning" text={linkMovedText(origin())} />}</Show>
      <Show when={props.refusals.credentials}>{(refusal) => <FieldMessage id={messages().refusal} severity="danger" text={refusal().text} />}</Show>
    </div>
  );
}

function SavedFields(props: { saved: CredentialsView }) {
  const id = createUniqueId();
  const labels = props.saved.scheme === "bearer" ? [message("request-token-label")] : [message("request-user-name-label"), message("request-password-label")];
  return (
    <div class="request-signin">
      <For each={labels}>
        {(label, index) => (
          <div class="bw-field">
            <label for={`${id}-${index()}`}>{label}</label>
            <input id={`${id}-${index()}`} class="bw-input request-mono" disabled={true} value={savedWord()} />
          </div>
        )}
      </For>
      <Show when={props.saved.allowUnencrypted}>
        <FieldMessage id={`${id}-http`} severity="info" text={allowedUnencrypted()} />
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
        label={message("request-sign-in")}
        summary={props.saved?.signIn === undefined ? undefined : savedWord()}
        preview={props.saved?.signIn === undefined ? undefined : <SavedFields saved={props.saved.signIn} />}
        kind={props.draft.signIn.kind}
        onKeep={() => props.onChange({ signIn: { kind: "keep" } })}
        onReplace={() => props.onChange({ signIn: { kind: "set", value: replacementOf(props.saved?.signIn) } })}
        onRemove={() => props.onChange({ signIn: { kind: "clear" } })}
      >
        <Show when={value()}>{(shown) => <Fields {...props} value={shown()} edit={edit} noteId={hasNote() ? noteId : undefined} isGroup={props.saved?.signIn === undefined} />}</Show>
      </SavedChoice>
      <Show when={hasNote()}>
        <Show when={isLoginSentUnencrypted(props.input, value())} fallback={<FieldMessage id={noteId} severity="info" text={linkLoginNote()} />}>
          <FieldMessage id={noteId} severity="warning" text={linkLoginUnencryptedNote()} />
        </Show>
      </Show>
    </>
  );
}
