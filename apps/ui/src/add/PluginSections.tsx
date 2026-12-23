// A row's plugin sections in the add dialog, and the sections `batch` steps
// share (PLUGINS §7.5 "The add dialog"): each under the app's own "From
// {plugin}" line, its fields drawn as in a plugin's settings. Each section
// keeps its controls while values change, so focus stays where it is.

import { Index, Show } from "solid-js";

import { FieldMessage } from "../components";
import { PluginSource } from "../components/PluginSource";
import { FormFields } from "../plugins/FormFields";
import type { AddPlugins, SectionView } from "./pluginForms";

function PluginSection(props: { plugins: AddPlugins; each: SectionView; rows?: number }) {
  const titleId = () => `${props.each.idPrefix}-title`;
  const rows = () => (props.rows === 1 ? "Applies to 1 row" : `Applies to ${props.rows ?? 0} rows`);
  return (
    <section class="add-plugin" aria-labelledby={titleId()}>
      <h3 id={titleId()} class="add-plugin-title">
        <PluginSource plugin={props.each.section.pluginName} />
      </h3>
      <Show when={props.rows !== undefined}>
        <p class="bw-field-message">{rows()}</p>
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
export function RowPluginSections(props: { plugins: AddPlugins; input: string }) {
  return <Index each={props.plugins.rowSections(props.input)}>{(each) => <PluginSection plugins={props.plugins} each={each()} />}</Index>;
}

/** The sections of `batch` steps, each shown once for the rows that run it. */
export function SharedPluginSections(props: { plugins: AddPlugins }) {
  return <Index each={props.plugins.shared()}>{(each) => <PluginSection plugins={props.plugins} each={each()} rows={each().rows} />}</Index>;
}
