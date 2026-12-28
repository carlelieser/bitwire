// A plugin page's Settings tab: the plugin's own form, saved with
// `plugin.setSettings`; a new host in a `url` field with `grant` is allowed
// first (PLUGINS §4 "User-chosen hosts").

import { createSignal, onCleanup, Show } from "solid-js";

import { Button, ConfirmDialog, InlineAlert, Prose } from "../../components";
import { message, sentence } from "../../i18n";
import type { Plugins } from "../context";
import type { PluginEntry } from "../contributions";
import { shownFields, startForm } from "../form";
import { type FormHandlers, FormFields } from "../FormFields";
import { failureText } from "../PluginFormSheet";
import type { Description } from "../schema";
import type { InvokeFailure } from "../refusal";
import type { FolderPicker } from "../../shell";
import { newPlaces, type Place, shownPlace } from "../grants";
import { FormSession, type FormView } from "../session";

export interface SettingsTabProps {
  plugins: Plugins;
  entry: PluginEntry;
  description: Description;
  chooseFolder?: FolderPicker;
  onOpenPermissions: () => void;
}

/** The places the shown `url` fields with `grant` would add, which the plugin can't reach yet; a hidden field's value is not sent. */
function placesToAllow(session: FormSession, entry: PluginEntry): Place[] {
  const form = session.view.form;
  const addresses = shownFields(form).flatMap((field) => {
    const value = form.values.get(field.id);
    return field.type === "url" && field.grant !== undefined && typeof value === "string" ? [{ grant: field.grant, url: value }] : [];
  });
  return newPlaces(addresses, entry.plugin.capabilities);
}

/** The confirmation that names each new place as it will be granted. */
function AllowPlaces(props: { pluginName: string; places: readonly Place[]; onAllow: () => void; onClose: () => void }) {
  const places = () => new Intl.ListFormat("en", { type: "conjunction" }).format(props.places.map(shownPlace));
  return (
    <ConfirmDialog
      title={sentence("plugins-allow-places-title", { plugin: props.pluginName, places: places() })}
      fromPlugin={props.pluginName}
      body={sentence("plugins-allow-places-body", { plugin: props.pluginName, places: places() })}
      keep={message("add-cancel")}
      confirm={message("plugins-allow-button")}
      confirmVariant="primary"
      onClose={props.onClose}
      onConfirm={props.onAllow}
    />
  );
}

function createSettingsSession(props: SettingsTabProps, onSaved: () => void) {
  return new FormSession({
    gateway: props.plugins.gateway,
    scheduler: props.plugins.scheduler,
    pluginId: props.entry.plugin.id,
    surface: "settings",
    form: startForm(props.description.settings, props.entry.settings ?? {}, props.entry.userInfoRemoved),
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
        <InlineAlert severity="danger" {...(shown().kind === "capability" ? { action: { label: message("plugins-open-permissions"), onClick: props.onOpenPermissions } } : {})}>
          <Prose text={failureText(shown(), props.pluginName)} />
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
        <span role="status">{message("plugins-saved-dot")}</span>
      </Show>
      <Button variant="primary" isBusy={props.view.pending.kind === "send"} onClick={() => props.onSave()}>
        {message("edit-save")}
      </Button>
    </div>
  );
}

export function SettingsTab(props: SettingsTabProps) {
  const [isSaved, setSaved] = createSignal(false);
  const session = createSettingsSession(props, () => setSaved(true));
  const [view, setView] = createSignal(session.view);
  const [asking, setAsking] = createSignal<{ places: Place[]; send: () => void }>();
  onCleanup(session.subscribe(() => setView(session.view)));
  onCleanup(() => session.close());
  const save = () =>
    session.submit((send) => {
      const places = placesToAllow(session, props.entry);
      places.length > 0 ? setAsking({ places, send }) : send();
    });
  return (
    <div class="plugin-settings">
      <Show when={props.description.settings.length > 0} fallback={<p class="settings-empty"><Prose text={sentence("plugins-no-settings", { plugin: props.entry.plugin.name })} /></p>}>
        <Failure view={view()} pluginName={props.entry.plugin.name} onOpenPermissions={props.onOpenPermissions} />
        <FormFields idPrefix={`plugin-settings-${props.entry.plugin.id}`} view={view()} groups={props.description.groups} handlers={handlersOf(props, session, () => setSaved(false))} />
        <SaveFooter view={view()} isSaved={isSaved()} onSave={save} />
      </Show>
      <Show when={asking()} keyed>
        {(asked) => <AllowPlaces pluginName={props.entry.plugin.name} places={asked.places} onAllow={asked.send} onClose={() => setAsking(undefined)} />}
      </Show>
    </div>
  );
}
