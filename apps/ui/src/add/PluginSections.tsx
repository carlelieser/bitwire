// A row's plugin sections in the add dialog, the sections each call's
// `batch` steps share, and the notes of plugins a row names but can't show
// (PLUGINS §7.5 "The add dialog"): each section under the app's own "From
// {plugin}" line, named for its row or its rows, its fields drawn as in a
// plugin's settings. Each section keeps its controls while values change,
// so focus stays where it is.

import { For, Index, Show } from "solid-js";

import { FieldMessage, Prose } from "../components";
import { sentence } from "../i18n";
import { PluginSource } from "../components/PluginSource";
import { FormFields } from "../plugins/FormFields";
import type { Entry } from "./model";
import type { AddPlugins, RowNotes, SectionView, SharedView } from "./pluginForms";
import type { Batch } from "./pluginRows";
import { appliesTo } from "./pluginWords";

function PluginSection(props: { plugins: AddPlugins; each: SectionView; applies?: string }) {
  const appliesId = () => `${props.each.idPrefix}-applies`;
  return (
    <section class="add-plugin" aria-label={props.each.label} aria-describedby={props.applies === undefined ? undefined : appliesId()}>
      <h3 class="add-plugin-title">
        <PluginSource plugin={props.each.section.pluginName} />
      </h3>
      <Show when={props.applies}>
        {(text) => (
          <p id={appliesId()} class="bw-field-message">
            {text()}
          </p>
        )}
      </Show>
      <Show when={props.each.refusal}>{(text) => <FieldMessage id={`${props.each.idPrefix}-refusal`} severity="danger" text={text()} />}</Show>
      <FormFields
        idPrefix={props.each.idPrefix}
        view={props.each.view}
        groups={props.each.section.groups}
        handlers={{
          edit: (fieldId, value) => props.plugins.edit(props.each.target, fieldId, value),
          retryOptions: (fieldId) => props.plugins.retryOptions(props.each.target, fieldId),
          press: () => undefined,
        }}
      />
    </section>
  );
}

/** The sections of one row: its resolver's answers and its own steps' options. */
export function RowPluginSections(props: { plugins: AddPlugins; entry: Entry }) {
  return <Index each={props.plugins.rowSections(props.entry)}>{(each) => <PluginSection plugins={props.plugins} each={each()} />}</Index>;
}

/** The sections of `batch` steps, each shown once for the rows of a call that run it, saying when those rows are several calls. */
export function SharedPluginSections(props: { plugins: AddPlugins; isSplit: (batch: Batch) => boolean }) {
  const appliesOf = (each: SharedView) => appliesTo(each, props.isSplit(each.batch));
  return <Index each={props.plugins.shared()}>{(each) => <PluginSection plugins={props.plugins} each={each()} applies={appliesOf(each())} />}</Index>;
}

function Note(props: { id: "plugins-options-off" | "plugins-options-undescribed" | "plugins-options-stalled"; plugin: string }) {
  return (
    <div class="add-entry-note">
      <Prose text={sentence(props.id, { plugin: props.plugin })} />
    </div>
  );
}

/** What a row says of the plugins it names whose fields it doesn't show. */
export function PluginNotes(props: { notes: RowNotes }) {
  return (
    <>
      <For each={props.notes.off}>{(plugin) => <Note id="plugins-options-off" plugin={plugin} />}</For>
      <For each={props.notes.undescribed}>{(plugin) => <Note id="plugins-options-undescribed" plugin={plugin} />}</For>
      <For each={props.notes.stalled}>{(plugin) => <Note id="plugins-options-stalled" plugin={plugin} />}</For>
    </>
  );
}
