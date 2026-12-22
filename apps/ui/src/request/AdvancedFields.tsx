// The request options of the add dialog's and the editor's Advanced section
// (FEATURES §5 "Advanced"). With `saved`, the headers and cookies a job
// already has show as names and counts to keep, replace, or remove: their
// values are never reported back.

import { createUniqueId, type JSX, Show } from "solid-js";

import { FieldMessage, Stepper } from "../components";
import { HeaderList } from "./HeaderList";
import { CONNECTIONS, connectionsOf, connectionsProblem, type RequestDraft, type SavedRequest, savedSummary } from "./model";
import type { OptionField, RequestRefusals } from "./refusal";
import { SecretInput } from "./SecretInput";
import "./request.css";

export interface RequestFieldsProps {
  draft: RequestDraft;
  /** What the job has saved; absent when adding. */
  saved?: SavedRequest | undefined;
  refusals: RequestRefusals;
  onChange: (change: Partial<RequestDraft>) => void;
  /** Lets a stale refusal go when its field is edited. */
  onEdit: (field: OptionField) => void;
  /** What the job's own limit or connections became elsewhere since the person typed over them, in words. */
  movedTo?: Partial<Record<"connections" | "downloadLimit", string>>;
}

/** The quiet hint under a field whose saved value moved after the person typed. */
export function movedHint(value: string): string {
  return `Changed elsewhere to ${value}`;
}

/** Connections, in the add dialog's Advanced section and as the editor's own field. */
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
      <label for={id}>Connections</label>
      <div class="request-connections">
        <Stepper
          id={id}
          label="Connections"
          text={props.draft.connections}
          placeholder={props.fallback === undefined ? "Default" : `Use default (${props.fallback})`}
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
      <TextOption {...props} field="userAgent" label="User agent" placeholder="Bitwire's own" />
      <TextOption {...props} field="referrer" label="Referrer" placeholder="https://example.com/page" />
    </>
  );
}

interface SavedChoiceProps {
  label: string;
  summary: string | undefined;
  kind: "keep" | "set" | "clear";
  onKeep: () => void;
  onReplace: () => void;
  onRemove: () => void;
  children: JSX.Element;
}

/** Where focus goes after a choice, so the keyboard is not left on a button that has gone. */
const FOCUS_AFTER = { replace: "input", remove: "[data-action='keep']", keep: "[data-action='replace']" } as const;

function ChoiceButton(props: { action: "keep" | "replace" | "remove"; label: string; onClick: () => void }) {
  return (
    <button type="button" class="bw-button" data-action={props.action} onClick={() => props.onClick()}>
      {props.label}
    </button>
  );
}

/** A saved secret: kept, replaced by what is typed, or removed; with nothing saved, only the fields. */
function SavedChoice(props: SavedChoiceProps) {
  let root: HTMLDivElement | undefined;
  const choose = (action: keyof typeof FOCUS_AFTER, apply: () => void) => {
    apply();
    queueMicrotask(() => root?.querySelector<HTMLElement>(FOCUS_AFTER[action])?.focus());
  };
  return (
    <Show when={props.summary} fallback={props.children}>
      {(summary) => (
        <div class="request-saved" role="group" aria-label={props.label} ref={root}>
          <Show when={props.kind !== "set"}>
            <span class="request-saved-label">{props.label}</span>
          </Show>
          <Show when={props.kind === "keep"}>
            <p class="request-saved-text">{summary()}</p>
            <div class="request-saved-actions">
              <ChoiceButton action="replace" label="Replace…" onClick={() => choose("replace", props.onReplace)} />
              <ChoiceButton action="remove" label="Remove" onClick={() => choose("remove", props.onRemove)} />
            </div>
          </Show>
          <Show when={props.kind === "clear"}>
            <p class="request-saved-text">{`${props.label} will be removed when you save.`}</p>
            <div class="request-saved-actions">
              <ChoiceButton action="keep" label="Keep" onClick={() => choose("keep", props.onKeep)} />
            </div>
          </Show>
          <Show when={props.kind === "set"}>
            {props.children}
            <div class="request-saved-actions">
              <ChoiceButton action="keep" label="Keep saved" onClick={() => choose("keep", props.onKeep)} />
            </div>
          </Show>
        </div>
      )}
    </Show>
  );
}

function HeadersOption(props: RequestFieldsProps) {
  const names = () => props.saved?.headerNames ?? [];
  return (
    <SavedChoice
      label="Headers"
      summary={savedSummary("header", names(), names().length)}
      kind={props.draft.headers.kind}
      onKeep={() => props.onChange({ headers: { kind: "keep" } })}
      onReplace={() => props.onChange({ headers: { kind: "set", value: [{ name: "", value: "" }] } })}
      onRemove={() => props.onChange({ headers: { kind: "clear" } })}
    >
      <Show when={props.draft.headers.kind === "set" ? props.draft.headers.value : undefined} fallback={null}>
        {(rows) => (
          <div class="bw-field">
            <span class="request-label">Headers</span>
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
      label="Cookies"
      summary={savedSummary("cookie", props.saved?.cookieNames ?? [], count())}
      kind={props.draft.cookies.kind}
      onKeep={() => props.onChange({ cookies: { kind: "keep" } })}
      onReplace={() => props.onChange({ cookies: { kind: "set", value: "" } })}
      onRemove={() => props.onChange({ cookies: { kind: "clear" } })}
    >
      <div class="bw-field">
        <label for={id}>Cookies</label>
        <SecretInput id={id} label="Cookies" placeholder="name=value; name=value" value={text()} isInvalid={props.refusals.cookies !== undefined} describedBy={props.refusals.cookies === undefined ? undefined : `${id}-message`} onInput={edit} />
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
        <FieldMessage id={`${id}-note`} severity="info" text="Only its site is shown; the page is kept unless you change it." />
      </Show>
    </div>
  );
}
