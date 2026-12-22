// The Category select, in the add dialog (a row's own) and in the job
// editor (FEATURES §5 "Add dialog", "Job editor"): "Automatic", which says
// what the rules pick, then every category.

import { createUniqueId, Show } from "solid-js";

import { FieldMessage, Select } from "../components";
import type { CategoryItem } from "../categories/list";
import { AUTOMATIC, categoryChoices, categoryName } from "./match";

export interface CategoryFieldProps {
  /** Unknown while the settings are read, or when that failed. */
  items: readonly CategoryItem[] | undefined;
  /** Why the categories could not be read, as the engine put it; the field words it. */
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
  const picked = props.items === undefined || props.automatic === undefined ? undefined : categoryName(props.automatic, props.items);
  return picked === undefined ? "Automatic" : `Automatic (${picked})`;
}

function options(props: CategoryFieldProps) {
  const choices = props.items === undefined ? [] : categoryChoices(props.items).map(({ id, name }) => ({ value: id, label: name }));
  return [{ value: AUTOMATIC, label: automaticLabel(props) }, ...choices];
}

export function CategoryField(props: CategoryFieldProps) {
  const id = createUniqueId();
  const message = () => props.refusal ?? (props.failure === undefined ? undefined : `Bitwire couldn't read the categories: ${props.failure}`);
  return (
    <div class="bw-field">
      <label for={id}>Category</label>
      <Select id={id} label="Category" value={props.value} options={options(props)} disabled={props.items === undefined} describedBy={`${id}-message`} invalid={message() !== undefined} onChange={props.onChange} />
      <Show when={message()} fallback={<FieldMessage id={`${id}-message`} severity="info" text={props.value === AUTOMATIC ? HINT_AUTOMATIC : HINT_CHOSEN} />}>
        {(text) => <FieldMessage id={`${id}-message`} severity="danger" text={text()} />}
      </Show>
    </div>
  );
}
