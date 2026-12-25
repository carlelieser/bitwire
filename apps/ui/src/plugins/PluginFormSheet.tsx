// A plugin's form in a sheet (FEATURES §5 "Plugins"): its title, message,
// fields, **Cancel**, and its submit label. The session decides; this draws.

import { createSignal, onCleanup, Show } from "solid-js";

import { Button, InlineAlert, Sheet, SheetDescription } from "../components";
import { endSentence } from "../engine/errors";
import { type FormHandlers, FormFields } from "./FormFields";
import type { InvokeFailure } from "./refusal";
import type { FolderPicker } from "../shell";
import type { Group } from "./schema";
import type { Availability, FormSession, FormView } from "./session";

export interface PluginFormSheetProps {
  pluginName: string;
  title: string;
  message?: string | undefined;
  submitLabel: string;
  session: FormSession;
  groups?: readonly Group[];
  idPrefix: string;
  chooseFolder?: FolderPicker;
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

const LOCKED: Readonly<Record<Exclude<Availability, "open">, (plugin: string) => string>> = {
  removed: (plugin) => `${plugin} was removed, so this form can't be sent.`,
  disabled: (plugin) => `${plugin} was turned off, so this form can't be sent.`,
  refused: (plugin) => `${plugin} sent settings Bitwire can't show.`,
};

function AvailabilityAlert(props: { view: FormView; pluginName: string }) {
  const locked = () => (props.view.availability === "open" ? undefined : LOCKED[props.view.availability]);
  return <Show when={locked()}>{(text) => <InlineAlert severity="warning">{text()(props.pluginName)}</InlineAlert>}</Show>;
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

/** The session's view as a signal; the session closes with the sheet. */
function sessionView(session: FormSession): () => FormView {
  const [view, setView] = createSignal(session.view);
  onCleanup(session.subscribe(() => setView(session.view)));
  onCleanup(() => session.close());
  return view;
}

function handlersOf(props: PluginFormSheetProps): FormHandlers {
  return {
    edit: (id, value) => props.session.edit(id, value),
    retryOptions: (id) => props.session.retryOptions(id),
    press: (id) => props.session.press(id),
    ...(props.chooseFolder === undefined ? {} : { chooseFolder: props.chooseFolder }),
  };
}

function SheetFooter(props: { view: FormView; submitLabel: string; onSubmit: () => void; onClose: () => void }) {
  return (
    <>
      <Button onClick={() => props.onClose()}>Cancel</Button>
      <Button variant="primary" disabled={props.view.availability !== "open"} isBusy={props.view.pending.kind === "send"} onClick={() => props.onSubmit()}>
        {props.submitLabel}
      </Button>
    </>
  );
}

export function PluginFormSheet(props: PluginFormSheetProps) {
  const view = sessionView(props.session);
  let body: HTMLDivElement | undefined;
  const submit = () => {
    props.session.submit();
    if (view().pending.kind === "none") {
      focusFirstInvalid(body);
    }
  };
  const footer = <SheetFooter view={view()} submitLabel={props.submitLabel} onSubmit={submit} onClose={props.onClose} />;
  return (
    <Sheet title={props.title} fromPlugin={props.pluginName} isOpen={true} onClose={() => props.onClose()} footer={footer}>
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
        <FormFields idPrefix={props.idPrefix} view={view()} groups={props.groups ?? []} handlers={handlersOf(props)} />
      </div>
    </Sheet>
  );
}
