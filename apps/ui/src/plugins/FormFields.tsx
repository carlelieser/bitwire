// A plugin form's shown fields in order, under their groups (PLUGINS §7.2):
// fields without a group first, then each group's under its heading. Each
// field keeps its control while values change, so focus stays where it is.

import { createMemo, For, Show } from "solid-js";

import { PluginText } from "../components";
import type { FormView } from "./session";
import { PluginField } from "./PluginField";
import { fieldMessages, fieldNotes } from "./problemText";
import type { FolderPicker } from "../shell";
import type { Field, FieldValue, Group } from "./schema";
import { shownFields } from "./form";

export interface FormHandlers {
  edit: (fieldId: string, value: FieldValue) => void;
  retryOptions: (fieldId: string) => void;
  press: (fieldId: string) => void;
  chooseFolder?: FolderPicker;
}

export interface FormFieldsProps {
  /** Makes every control's id unique on the page. */
  idPrefix: string;
  view: FormView;
  groups: readonly Group[];
  handlers: FormHandlers;
}

/** The shown fields under `group`; with no group, those whose group is none of the form's. */
function fieldsIn(fields: readonly Field[], groups: readonly Group[], group: Group | undefined): Field[] {
  if (group !== undefined) {
    return fields.filter((field) => field.group === group.id);
  }
  return fields.filter((field) => !groups.some((known) => known.id === field.group));
}

export function FormFields(props: FormFieldsProps) {
  const messages = createMemo(() => fieldMessages(props.view.form, props.view.options));
  const notes = createMemo(() => fieldNotes(props.view.form));
  const shown = createMemo(() => shownFields(props.view.form));
  const fieldsOf = (group: Group | undefined) => fieldsIn(shown(), props.groups, group);
  const isLocked = () => props.view.pending.kind !== "none" || props.view.availability !== "open";
  const field = (each: Field) => (
    <PluginField
      field={each}
      value={props.view.form.values.get(each.id)}
      inputId={`${props.idPrefix}-${each.id}`}
      message={messages().get(each.id)}
      note={notes().get(each.id)}
      isDisabled={isLocked()}
      isSaved={props.view.form.savedSecrets.has(each.id)}
      isBusy={props.view.pending.kind === "button" && props.view.pending.fieldId === each.id}
      options={props.view.options.get(each.id)}
      onChange={(value) => props.handlers.edit(each.id, value)}
      onRetry={() => props.handlers.retryOptions(each.id)}
      onPress={() => props.handlers.press(each.id)}
      chooseFolder={props.handlers.chooseFolder}
    />
  );
  return (
    <div class="plugin-form" aria-busy={props.view.pending.kind !== "none"}>
      <For each={fieldsOf(undefined)}>{field}</For>
      <For each={props.groups}>
        {(group) => (
          <Show when={fieldsOf(group).length > 0}>
            <fieldset class="plugin-group">
              <legend class="plugin-group-title">
                <PluginText text={group.label} />
              </legend>
              <Show when={group.description}>
                {(text) => (
                  <p class="bw-field-message">
                    <PluginText text={text()} />
                  </p>
                )}
              </Show>
              <For each={fieldsOf(group)}>{field}</For>
            </fieldset>
          </Show>
        )}
      </For>
    </div>
  );
}
