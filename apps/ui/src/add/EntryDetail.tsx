import { type Accessor, type JSX, Show } from "solid-js";

import type { LiveCategories } from "../categories/list";
import { AUTOMATIC } from "../category/match";
import { message } from "../i18n";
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

export type Destination = (entry: Entry) => string | undefined;

interface EntryNameProps extends EntryFieldProps {
  destination: Destination;
  /** What the engine said of each row's name; absent where nothing asks. */
  names?: Accessor<NameState> | undefined;
}

export function EntryName(props: EntryNameProps) {
  return (
    <div class="bw-field">
      <label for="add-name">{message("add-name-label")}</label>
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

/** The dialog says which file Overwrite replaces, since a server's suggestion would change it. */
function EntryOverwrite(props: EntryNameProps) {
  const overwriteMessage = () => {
    if (!canOverwrite(props.entry)) {
      return message("add-overwrite-type-name");
    }
    const folder = props.destination(props.entry) ?? message("add-folder-fallback");
    const preview = props.names === undefined ? undefined : previewOf(props.names(), props.entry.input);
    return isOverwritten(props.entry) && !isReplaceRuledOut(preview) ? message("add-overwrite-exists", { name: typedName(props.entry), folder }) : undefined;
  };
  return (
    <>
      <div class="add-overwrite">
        <Checkbox
          label={message("add-overwrite-label")}
          isChecked={isOverwritten(props.entry)}
          disabled={!canOverwrite(props.entry)}
          describedBy={overwriteMessage() === undefined ? undefined : OVERWRITE_MESSAGE}
          onChange={(isOn) => props.form.setOverwrite(props.entry.input, isOn)}
        />
      </div>
      {/* Always on the page, so a screen reader hears the words that arrive when the box is ticked. */}
      <div role="status" class="add-overwrite-status">
        <Show when={overwriteMessage()}>{(text) => <FieldMessage id={OVERWRITE_MESSAGE} severity="info" text={text()} />}</Show>
      </div>
    </>
  );
}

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
        {message("add-use-published-checksum")}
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
  return (
    <div class="add-detail" role="group" aria-label={message(props.hasPlugins === true ? "add-detail-label-plugins" : "add-detail-label", { name: suggestedName(props.entry) })}>
      <EntryName form={props.form} entry={props.entry} destination={props.destination} names={props.names} />
      <EntryCategory form={props.form} entry={props.entry} categories={props.categories} />
      <EntryChecksum form={props.form} entry={props.entry} />
      {props.plugins}
      <EntryAdvanced {...props} />
    </div>
  );
}
