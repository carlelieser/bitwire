// The Name and Checksum of the row being looked at (FEATURES §5 "Add dialog").
// With one row they sit apart, Name above Folder and Checksum below Queue
// ("Layout, one URL"); with several, together in the row's detail panel.

import { type Accessor, type JSX, Show } from "solid-js";

import type { LiveCategories } from "../categories/list";
import { AUTOMATIC } from "../category/match";
import { CategoryField } from "../category/CategoryField";
import { ChecksumField } from "../checksum/ChecksumField";
import { publishedLabel } from "../checksum/published";
import { Button, Checkbox, FieldMessage } from "../components";
import type { AdvancedState } from "./advanced";
import { AdvancedSection } from "./AdvancedSection";
import { isReplaceRuledOut } from "./nameClash";
import { type NameState, previewOf } from "./namePreview";
import type { AddForm } from "./form";
import { automaticCategory, canOverwrite, canUsePublished, type Entry, isOverwritten, isPublishedInUse, publishedChecksum, suggestedName, typedName } from "./model";

const OVERWRITE_MESSAGE = "add-overwrite-message";

interface EntryFieldProps {
  form: AddForm;
  entry: Entry;
}

/** The folder a row is saved to, when it can be known. */
export type Destination = (entry: Entry) => string | undefined;

interface EntryNameProps extends EntryFieldProps {
  destination: Destination;
  /** What the engine said of each row's name; absent where nothing asks. */
  names?: Accessor<NameState> | undefined;
}

export function EntryName(props: EntryNameProps) {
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
      <EntryOverwrite {...props} />
    </div>
  );
}

/** **Overwrite** replaces the file of the typed name in the folder the row is saved to; the dialog says which, since a server's suggestion would change it. */
function EntryOverwrite(props: EntryNameProps) {
  const message = () => {
    if (!canOverwrite(props.entry)) {
      return "Type the name of the file to replace.";
    }
    const folder = props.destination(props.entry) ?? "the folder it is saved to";
    const preview = props.names === undefined ? undefined : previewOf(props.names(), props.entry.input);
    return isOverwritten(props.entry) && !isReplaceRuledOut(preview) ? `If ${typedName(props.entry)} exists in ${folder}, it goes to the Trash when the download is complete.` : undefined;
  };
  return (
    <>
      <div class="add-overwrite">
        <Checkbox
          label="Overwrite"
          isChecked={isOverwritten(props.entry)}
          disabled={!canOverwrite(props.entry)}
          describedBy={message() === undefined ? undefined : OVERWRITE_MESSAGE}
          onChange={(isOn) => props.form.setOverwrite(props.entry.input, isOn)}
        />
      </div>
      {/* Always on the page, so a screen reader hears the words that arrive when the box is ticked. */}
      <div role="status" class="add-overwrite-status">
        <Show when={message()}>{(text) => <FieldMessage id={OVERWRITE_MESSAGE} severity="info" text={text()} />}</Show>
      </div>
    </>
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

export function EntryDetail(props: EntryNameProps & { categories: Accessor<LiveCategories>; state: AdvancedState; fallback: number | undefined; plugins?: JSX.Element; hasPlugins?: boolean }) {
  const label = () => (props.hasPlugins === true ? "Name, category, checksum, and plugin options" : "Name, category, and checksum");
  return (
    <div class="add-detail" role="group" aria-label={`${label()} of ${suggestedName(props.entry)}`}>
      <EntryName form={props.form} entry={props.entry} destination={props.destination} names={props.names} />
      <EntryCategory form={props.form} entry={props.entry} categories={props.categories} />
      <EntryChecksum form={props.form} entry={props.entry} />
      {props.plugins}
      <EntryAdvanced {...props} />
    </div>
  );
}
