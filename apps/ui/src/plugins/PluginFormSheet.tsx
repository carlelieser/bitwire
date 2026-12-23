// A plugin's form in a sheet (FEATURES §5 "Plugins"): its title, message,
// fields, **Cancel**, and its submit label. The session decides; this draws.

import { createSignal, onCleanup, Show } from "solid-js";

import { Button, InlineAlert, Sheet, SheetDescription } from "../components";
import { endSentence } from "../engine/errors";
import { type FormHandlers, FormFields } from "./FormFields";
import type { InvokeFailure } from "./refusal";
import type { Group } from "./schema";
import type { FormSession, FormView } from "./session";

export interface PluginFormSheetProps {
  pluginName: string;
  title: string;
  message?: string | undefined;
  submitLabel: string;
  session: FormSession;
  groups?: readonly Group[];
  idPrefix: string;
  chooseFolder?: (current: string) => Promise<string | null>;
  /** Opens the plugin's Permissions tab, for a capability it lacks. */
  onOpenPermissions?: () => void;
  onClose: () => void;
}

/** The words for a failure that is not a refused value. */
export function failureText(failure: Exclude<InvokeFailure, { kind: "fields" }>, pluginName: string): string {
  const reason = endSentence(failure.reason);
  switch (failure.kind) {
    case "plugin":
      return `${pluginName} couldn't do this: ${reason}`;
    case "capability":
      return `${pluginName} isn't allowed to do this: ${reason}`;
    case "other":
      return `This didn't go through: ${reason}`;
  }
}

function AvailabilityAlert(props: { view: FormView; pluginName: string }) {
  return (
    <Show when={props.view.availability !== "open"}>
      <InlineAlert severity="warning">{props.view.availability === "removed" ? `${props.pluginName} was removed, so this form can't be sent.` : `${props.pluginName} was turned off, so this form can't be sent.`}</InlineAlert>
    </Show>
  );
}

function FailureAlert(props: { view: FormView; pluginName: string; onOpenPermissions: (() => void) | undefined }) {
  const failure = () => {
    const shown = props.view.failure;
    return shown === undefined || shown.kind === "fields" ? undefined : shown;
  };
  const action = () => (failure()?.kind === "capability" && props.onOpenPermissions !== undefined ? { label: "Open Permissions", onClick: props.onOpenPermissions } : undefined);
  return <Show when={failure()}>{(shown) => <InlineAlert severity="danger" {...(action() === undefined ? {} : { action: action() })}>{failureText(shown(), props.pluginName)}</InlineAlert>}</Show>;
}

/** After a send the client refused, focus goes to the first field it refused. */
function focusFirstInvalid(root: HTMLElement | undefined): void {
  queueMicrotask(() => root?.querySelector<HTMLElement>("[aria-invalid='true'], [aria-invalid='true'] input")?.focus());
}

export function PluginFormSheet(props: PluginFormSheetProps) {
  const [view, setView] = createSignal(props.session.view);
  onCleanup(props.session.subscribe(() => setView(props.session.view)));
  onCleanup(() => props.session.close());
  let body: HTMLDivElement | undefined;
  const handlers: FormHandlers = {
    edit: (id, value) => props.session.edit(id, value),
    retryOptions: (id) => props.session.retryOptions(id),
    press: (id) => props.session.press(id),
    ...(props.chooseFolder === undefined ? {} : { chooseFolder: props.chooseFolder }),
  };
  const submit = () => {
    props.session.submit();
    if (view().pending.kind === "none") {
      focusFirstInvalid(body);
    }
  };
  const footer = (
    <>
      <Button onClick={() => props.onClose()}>Cancel</Button>
      <Button variant="primary" disabled={view().availability !== "open"} isBusy={view().pending.kind === "send"} onClick={submit}>
        {props.submitLabel}
      </Button>
    </>
  );
  return (
    <Sheet title={props.title} isOpen={true} onClose={() => props.onClose()} footer={footer}>
      <div ref={body} class="plugin-sheet-body">
        <Show when={props.message}>
          {(text) => (
            <SheetDescription>
              <p class="plugin-message">{text()}</p>
            </SheetDescription>
          )}
        </Show>
        <AvailabilityAlert view={view()} pluginName={props.pluginName} />
        <FailureAlert view={view()} pluginName={props.pluginName} onOpenPermissions={props.onOpenPermissions} />
        <FormFields idPrefix={props.idPrefix} view={view()} groups={props.groups ?? []} handlers={handlers} />
      </div>
    </Sheet>
  );
}
