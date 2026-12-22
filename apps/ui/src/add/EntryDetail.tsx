// The Name and Checksum of the row being looked at (FEATURES §5 "Add dialog").
// With one row they sit apart, Name above Folder and Checksum below Queue
// ("Layout, one URL"); with several, together in the row's detail panel.

import { type Accessor, Show } from "solid-js";

import type { LiveCategories } from "../categories/list";
import { AUTOMATIC } from "../category/match";
import { CategoryField } from "../category/CategoryField";
import { ChecksumField } from "../checksum/ChecksumField";
import { publishedLabel } from "../checksum/published";
import { Button } from "../components";
import type { AdvancedState } from "./advanced";
import { AdvancedSection } from "./AdvancedSection";
import type { AddForm } from "./form";
import { automaticCategory, canUsePublished, type Entry, isPublishedInUse, publishedChecksum, suggestedName } from "./model";

interface EntryFieldProps {
  form: AddForm;
  entry: Entry;
}

export function EntryName(props: EntryFieldProps) {
  return (
    <div class="bw-field">
      <label for="add-name">Name</label>
      <input
        id="add-name"
        class="bw-input"
        spellcheck={false}
        placeholder={suggestedName(props.entry)}
        value={props.entry.name ?? ""}
        onInput={(event) => props.form.setName(props.entry.input, event.currentTarget.value)}
      />
    </div>
  );
}

/** The row's category: Automatic, which says what the rules pick for its name and type now, or one chosen by hand. */
export function EntryCategory(props: EntryFieldProps & { categories: Accessor<LiveCategories> }) {
  const items = () => (props.categories().isLoaded ? props.categories().items : undefined);
  const automatic = () => {
    const found = items();
    return found === undefined ? undefined : automaticCategory(props.entry, found);
  };
  return (
    <CategoryField
      items={items()}
      failure={props.categories().failure}
      value={props.entry.category ?? AUTOMATIC}
      automatic={automatic()}
      refusal={props.entry.categoryRefusal}
      onChange={(category) => props.form.setCategory(props.entry.input, category)}
    />
  );
}

/** With a checksum published next to the URL, **Use published checksum** fills the empty field with it (FEATURES F-4.1). */
export function EntryChecksum(props: EntryFieldProps) {
  let field: HTMLInputElement | undefined;
  const published = () => publishedChecksum(props.entry);
  const inUse = () => isPublishedInUse(props.entry);
  const origin = () => {
    const found = published();
    return found !== undefined && inUse() ? publishedLabel(found) : undefined;
  };
  const offer = (
    <Show when={canUsePublished(props.entry)}>
      <Button
        onClick={() => {
          props.form.usePublished(props.entry.input);
          // The button goes once used; focus stays in the dialog, on what it filled.
          field?.focus();
        }}
      >
        Use published checksum
      </Button>
    </Show>
  );
  return (
    <ChecksumField
      value={props.entry.checksum ?? ""}
      origin={origin()}
      action={offer}
      inputRef={(input) => (field = input)}
      onInput={(text) => props.form.setChecksum(props.entry.input, text)}
    />
  );
}

export function EntryAdvanced(props: EntryFieldProps & { state: AdvancedState; fallback: number | undefined }) {
  return <AdvancedSection form={props.form} entry={props.entry} state={props.state} fallback={props.fallback} />;
}

export function EntryDetail(props: EntryFieldProps & { categories: Accessor<LiveCategories>; state: AdvancedState; fallback: number | undefined }) {
  return (
    <div class="add-detail" role="group" aria-label={`Name, category, and checksum of ${suggestedName(props.entry)}`}>
      <EntryName form={props.form} entry={props.entry} />
      <EntryCategory form={props.form} entry={props.entry} categories={props.categories} />
      <EntryChecksum form={props.form} entry={props.entry} />
      <EntryAdvanced {...props} />
    </div>
  );
}
