// The Category select, in the add dialog (a row's own) and in the job
// editor (FEATURES §5 "Add dialog", "Job editor"): "Automatic", which says
// what the rules pick, then every category.

import { createUniqueId, Show } from "solid-js";

import { FieldMessage, Select } from "../components";
import { AUTOMATIC, type CategoryLists, categoryChoices, categoryName } from "./match";

export interface CategoryFieldProps {
  /** Unknown while the settings are read, or when that failed. */
  lists: CategoryLists | undefined;
  /** What could not be read, shown under the field. */
  failure?: string | undefined;
  /** A category's id, or `AUTOMATIC`. */
  value: string;
  /** The category the rules pick now; none when it is not known. */
  automatic: string | undefined;
  /** The engine's refusal, which holds until the value changes. */
  refusal?: string | undefined;
  onChange: (value: string) => void;
}

const HINT_AUTOMATIC = "Chosen from the name and type of the file.";
const HINT_CHOSEN = "Chosen by hand. Choose Automatic to go back to the rules.";

function automaticLabel(props: CategoryFieldProps): string {
  const picked = props.lists === undefined || props.automatic === undefined ? undefined : categoryName(props.automatic, props.lists);
  return picked === undefined ? "Automatic" : `Automatic (${picked})`;
}

function options(props: CategoryFieldProps) {
  const choices = props.lists === undefined ? [] : categoryChoices(props.lists).map(({ id, name }) => ({ value: id, label: name }));
  return [{ value: AUTOMATIC, label: automaticLabel(props) }, ...choices];
}

export function CategoryField(props: CategoryFieldProps) {
  const id = createUniqueId();
  const message = () => props.refusal ?? props.failure;
  return (
    <div class="bw-field">
      <label for={id}>Category</label>
      <Select id={id} label="Category" value={props.value} options={options(props)} disabled={props.lists === undefined} onChange={props.onChange} />
      <Show when={message()} fallback={<FieldMessage id={`${id}-message`} severity="info" text={props.value === AUTOMATIC ? HINT_AUTOMATIC : HINT_CHOSEN} />}>
        {(text) => <FieldMessage id={`${id}-message`} severity="danger" text={text()} />}
      </Show>
    </div>
  );
}
