// With `saved`, the headers and cookies a job already has show as names and
// counts: their values are never reported back (FEATURES §5 "Advanced").

import { createUniqueId, Show } from "solid-js";

import { FieldMessage, Stepper } from "../components";
import { message } from "../i18n";
import type { RequestFieldsProps } from "./fieldProps";
import { HeaderList } from "./HeaderList";
import { CONNECTIONS, connectionsOf, connectionsProblem, savedSummary } from "./model";
import { SavedChoice } from "./SavedChoice";
import { SecretInput } from "./SecretInput";
import { SignInOption } from "./SignInField";
import "./request.css";

export function movedHint(value: string): string {
  return message("request-changed-elsewhere", { value });
}

export function ConnectionsField(props: RequestFieldsProps & { fallback: number | undefined }) {
  const id = createUniqueId();
  const problem = () => connectionsProblem(props.draft) ?? props.refusals.maxConnections?.text;
  const value = () => {
    const checked = connectionsOf(props.draft.connections);
    return ("value" in checked ? checked.value : undefined) ?? props.fallback ?? CONNECTIONS.min;
  };
  const set = (connections: string) => {
    props.onChange({ connections });
    props.onEdit("maxConnections");
  };
  return (
    <div class="bw-field">
      <label for={id}>{message("request-connections-label")}</label>
      <div class="request-connections">
        <Stepper
          id={id}
          label={message("request-connections-label")}
          text={props.draft.connections}
          placeholder={props.fallback === undefined ? message("request-fallback-default") : message("request-use-default", { fallback: props.fallback })}
          value={value()}
          min={CONNECTIONS.min}
          max={CONNECTIONS.max}
          isInvalid={problem() !== undefined}
          describedBy={problem() === undefined ? undefined : `${id}-message`}
          onInput={set}
          onCommit={set}
        />
      </div>
      <Show when={problem()}>{(text) => <FieldMessage id={`${id}-message`} severity="danger" text={text()} />}</Show>
      <Show when={props.movedTo?.connections}>{(value) => <FieldMessage id={`${id}-moved`} severity="info" text={movedHint(value())} />}</Show>
    </div>
  );
}

export function AdvancedFields(props: RequestFieldsProps) {
  return (
    <>
      <HeadersOption {...props} />
      <CookiesOption {...props} />
      <SignInOption {...props} />
      <TextOption {...props} field="userAgent" label={message("request-user-agent-label")} placeholder={message("request-user-agent-placeholder")} />
      <TextOption {...props} field="referrer" label={message("request-referrer-label")} placeholder="https://example.com/page" />
    </>
  );
}

function HeadersOption(props: RequestFieldsProps) {
  const names = () => props.saved?.headerNames ?? [];
  return (
    <SavedChoice
      label={message("request-headers-label")}
      summary={savedSummary("header", names(), names().length)}
      kind={props.draft.headers.kind}
      onKeep={() => props.onChange({ headers: { kind: "keep" } })}
      onReplace={() => props.onChange({ headers: { kind: "set", value: [{ name: "", value: "" }] } })}
      onRemove={() => props.onChange({ headers: { kind: "clear" } })}
    >
      <Show when={props.draft.headers.kind === "set" ? props.draft.headers.value : undefined} fallback={null}>
        {(rows) => (
          <div class="bw-field">
            <span class="request-label">{message("request-headers-label")}</span>
            <HeaderList
              rows={rows()}
              refusal={props.refusals.headers}
              onChange={(next) => {
                props.onChange({ headers: { kind: "set", value: next } });
                props.onEdit("headers");
              }}
            />
          </div>
        )}
      </Show>
    </SavedChoice>
  );
}

function CookiesOption(props: RequestFieldsProps) {
  const id = createUniqueId();
  const count = () => props.saved?.cookieCount ?? 0;
  const text = () => (props.draft.cookies.kind === "set" ? props.draft.cookies.value : "");
  const edit = (value: string) => {
    props.onChange({ cookies: { kind: "set", value } });
    props.onEdit("cookies");
  };
  return (
    <SavedChoice
      label={message("request-cookies-label")}
      summary={savedSummary("cookie", props.saved?.cookieNames ?? [], count())}
      kind={props.draft.cookies.kind}
      onKeep={() => props.onChange({ cookies: { kind: "keep" } })}
      onReplace={() => props.onChange({ cookies: { kind: "set", value: "" } })}
      onRemove={() => props.onChange({ cookies: { kind: "clear" } })}
    >
      <div class="bw-field">
        <label for={id}>{message("request-cookies-label")}</label>
        <SecretInput id={id} label={message("request-cookies-label")} placeholder={message("request-cookies-placeholder")} value={text()} isInvalid={props.refusals.cookies !== undefined} describedBy={props.refusals.cookies === undefined ? undefined : `${id}-message`} onInput={edit} />
        <Show when={props.refusals.cookies}>{(refusal) => <FieldMessage id={`${id}-message`} severity="danger" text={refusal().text} />}</Show>
      </div>
    </SavedChoice>
  );
}

function TextOption(props: RequestFieldsProps & { field: "userAgent" | "referrer"; label: string; placeholder: string }) {
  const id = createUniqueId();
  const refusal = () => props.refusals[props.field];
  return (
    <div class="bw-field">
      <label for={id}>{props.label}</label>
      <input
        id={id}
        class="bw-input request-mono"
        spellcheck={false}
        autocomplete="off"
        placeholder={props.placeholder}
        value={props.draft[props.field]}
        aria-invalid={refusal() !== undefined}
        aria-describedby={refusal() === undefined ? undefined : `${id}-message`}
        onInput={(event) => {
          props.onChange({ [props.field]: event.currentTarget.value });
          props.onEdit(props.field);
        }}
      />
      <Show when={refusal()}>{(shown) => <FieldMessage id={`${id}-message`} severity="danger" text={shown().text} />}</Show>
      <Show when={props.field === "referrer" && (props.saved?.referrer ?? "") !== ""}>
        <FieldMessage id={`${id}-note`} severity="info" text={message("request-referrer-note")} />
      </Show>
    </div>
  );
}
