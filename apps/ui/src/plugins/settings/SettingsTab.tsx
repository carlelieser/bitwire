// A plugin page's Settings tab: the plugin's own form, saved with
// `plugin.setSettings`; a new host in a `url` field with `grant` is allowed
// first (PLUGINS §4 "User-chosen hosts").

import { createSignal, onCleanup, Show } from "solid-js";

import { Button, ConfirmDialog, InlineAlert } from "../../components";
import type { Plugins } from "../context";
import type { PluginEntry } from "../contributions";
import { startForm } from "../form";
import { type FormHandlers, FormFields } from "../FormFields";
import { failureText } from "../PluginFormSheet";
import type { Description } from "../schema";
import type { InvokeFailure } from "../refusal";
import { FormSession, type FormView } from "../session";
import { newHosts } from "./rows";

export interface SettingsTabProps {
  plugins: Plugins;
  entry: PluginEntry;
  description: Description;
  chooseFolder?: (current: string) => Promise<string | null>;
  onOpenPermissions: () => void;
}

/** The hosts of the form's `url` fields with `grant` that the plugin can't reach yet. */
function hostsToAllow(session: FormSession, entry: PluginEntry): string[] {
  const form = session.view.form;
  const urls = form.fields.flatMap((field) => {
    const value = form.values.get(field.id);
    return field.type === "url" && field.grant !== undefined && typeof value === "string" ? [value] : [];
  });
  return newHosts(urls, entry.plugin.capabilities);
}

function createSettingsSession(props: SettingsTabProps, onSaved: () => void) {
  return new FormSession({
    gateway: props.plugins.gateway,
    scheduler: props.plugins.scheduler,
    pluginId: props.entry.plugin.id,
    form: startForm(props.description.settings, props.entry.settings ?? {}),
    jobIds: [],
    send: (values) => props.plugins.gateway.setSettings(props.entry.plugin.id, values).then(() => undefined),
    onEffects: (effects) => void props.plugins.runner.perform(effects, { pluginId: props.entry.plugin.id, pluginName: props.entry.plugin.name, actionId: "", jobIds: [] }),
    onSent: onSaved,
  });
}

type ShownFailure = Exclude<InvokeFailure, { kind: "fields" }>;

function Failure(props: { view: FormView; pluginName: string; onOpenPermissions: () => void }) {
  const failure = (): ShownFailure | undefined => (props.view.failure?.kind === "fields" ? undefined : props.view.failure);
  return (
    <Show when={failure()}>
      {(shown) => (
        <InlineAlert severity="danger" {...(shown().kind === "capability" ? { action: { label: "Open Permissions", onClick: props.onOpenPermissions } } : {})}>
          {failureText(shown(), props.pluginName)}
        </InlineAlert>
      )}
    </Show>
  );
}

function handlersOf(props: SettingsTabProps, session: FormSession, onEdit: () => void): FormHandlers {
  return {
    edit: (id, value) => (onEdit(), session.edit(id, value)),
    retryOptions: (id) => session.retryOptions(id),
    press: (id) => session.press(id),
    ...(props.chooseFolder === undefined ? {} : { chooseFolder: props.chooseFolder }),
  };
}

function SaveFooter(props: { view: FormView; isSaved: boolean; onSave: () => void }) {
  return (
    <div class="plugin-settings-footer">
      <Show when={props.isSaved}>
        <span role="status">Saved.</span>
      </Show>
      <Button variant="primary" isBusy={props.view.pending.kind === "send"} onClick={() => props.onSave()}>
        Save
      </Button>
    </div>
  );
}

export function SettingsTab(props: SettingsTabProps) {
  const [isSaved, setSaved] = createSignal(false);
  const session = createSettingsSession(props, () => setSaved(true));
  const [view, setView] = createSignal(session.view);
  const [asking, setAsking] = createSignal<string[]>([]);
  onCleanup(session.subscribe(() => setView(session.view)));
  onCleanup(() => session.close());
  const save = () => {
    const hosts = hostsToAllow(session, props.entry);
    hosts.length > 0 ? setAsking(hosts) : session.submit();
  };
  const host = () => asking().join(", ");
  return (
    <div class="plugin-settings">
      <Show when={props.description.settings.length > 0} fallback={<p class="settings-empty">{props.entry.plugin.name} has no settings.</p>}>
        <Failure view={view()} pluginName={props.entry.plugin.name} onOpenPermissions={props.onOpenPermissions} />
        <FormFields idPrefix={`plugin-settings-${props.entry.plugin.id}`} view={view()} groups={props.description.groups} handlers={handlersOf(props, session, () => setSaved(false))} />
        <SaveFooter view={view()} isSaved={isSaved()} onSave={save} />
      </Show>
      <Show when={asking().length > 0}>
        <ConfirmDialog
          title={`Allow ${props.entry.plugin.name} to connect to ${host()}?`}
          body={`${props.entry.plugin.name} can then reach ${host()}. You can revoke this in Permissions.`}
          keep="Cancel"
          confirm="Allow"
          onClose={() => setAsking([])}
          onConfirm={() => (setAsking([]), session.submit())}
        />
      </Show>
    </div>
  );
}
