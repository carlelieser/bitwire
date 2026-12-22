// The fields of the Filter popover (FEATURES §5 "Job list"): state, queue, category, date added, and size.

import { type JSX, Show } from "solid-js";

import { Checkbox, FieldMessage, Select, type SelectOption } from "../components";
import { type FilterProblem, type FilterProblems, type JobFilters, type RangeEnd, SIZE_UNITS, type SizeUnit } from "./filters";
import type { CategoryItem } from "../sidebar/categories";
import { STATE_ORDER } from "../sidebar/views";
import { VIEW_LABELS, type ViewState } from "./format";

export interface FieldsProps {
  filters: JobFilters;
  onChange: (filters: JobFilters) => void;
}

const UNIT_OPTIONS: SelectOption<SizeUnit>[] = (Object.keys(SIZE_UNITS) as SizeUnit[]).map((unit) => ({ value: unit, label: unit }));

function toggled(states: readonly ViewState[], state: ViewState, isOn: boolean): ViewState[] {
  return STATE_ORDER.filter((candidate) => (candidate === state ? isOn : states.includes(candidate)));
}

export function StateField(props: FieldsProps) {
  return (
    <fieldset class="filter-group">
      <legend>State</legend>
      {STATE_ORDER.map((state) => (
        <Checkbox label={VIEW_LABELS[state]} isChecked={props.filters.states.includes(state)} onChange={(isOn) => props.onChange({ ...props.filters, states: toggled(props.filters.states, state, isOn) })} />
      ))}
    </fieldset>
  );
}

/** The select's choice for no queue filter: an empty value is no choice to it. */
const ANY_QUEUE = "any";

export function QueueField(props: FieldsProps & { queues: ReadonlyMap<string, string> }) {
  const options = () => [{ value: ANY_QUEUE, label: "Any queue" }, ...[...props.queues].map(([value, label]) => ({ value, label }))];
  const choose = (value: string) => props.onChange({ ...props.filters, queue: value === ANY_QUEUE ? "" : value });
  return (
    <div class="bw-field">
      <label for="filter-queue">Queue</label>
      <Select id="filter-queue" label="Queue" value={props.filters.queue === "" ? ANY_QUEUE : props.filters.queue} options={options()} onChange={choose} />
    </div>
  );
}

/** The select's choice for no category filter. */
const ANY_CATEGORY = "any";

export function CategoryField(props: FieldsProps & { categories: readonly CategoryItem[] }) {
  const options = () => [{ value: ANY_CATEGORY, label: "Any category" }, ...props.categories.map(({ id, name }) => ({ value: id, label: name }))];
  const choose = (value: string) => props.onChange({ ...props.filters, category: value === ANY_CATEGORY ? "" : value });
  return (
    <div class="bw-field">
      <label for="filter-category">Category</label>
      <Select id="filter-category" label="Category" value={props.filters.category === "" ? ANY_CATEGORY : props.filters.category} options={options()} onChange={choose} />
    </div>
  );
}

/** Two inputs that bound one range, and what is wrong with them; the message is announced when it appears. */
function RangeField(props: { legend: string; problem: FilterProblem | undefined; messageId: string; children: JSX.Element }) {
  return (
    <fieldset class="filter-group">
      <legend>{props.legend}</legend>
      <div class="filter-range">{props.children}</div>
      <div role="status">
        <Show when={props.problem}>{(problem) => <FieldMessage id={props.messageId} severity="danger" text={problem().text} />}</Show>
      </div>
    </fieldset>
  );
}

interface InputProps {
  label: string;
  value: string;
  type: "date" | "text";
  /** The range's problem and which of its ends is this input. */
  problem: FilterProblem | undefined;
  end: RangeEnd;
  messageId: string;
  onInput: (value: string) => void;
}

function Input(props: InputProps) {
  const isInvalid = () => props.problem?.ends.includes(props.end) === true;
  return (
    <label class="filter-input">
      {props.label}
      <input class="bw-input numeric" type={props.type} inputmode={props.type === "text" ? "decimal" : undefined} autocomplete="off" value={props.value} aria-invalid={isInvalid()} aria-describedby={isInvalid() ? props.messageId : undefined} onInput={(event) => props.onInput(event.currentTarget.value)} />
    </label>
  );
}

export function DateField(props: FieldsProps & { problems: FilterProblems }) {
  const range = () => ({ problem: props.problems.date, messageId: "filter-date-message", type: "date" as const });
  return (
    <RangeField legend="Date added" problem={props.problems.date} messageId="filter-date-message">
      <Input {...range()} label="From" end="first" value={props.filters.addedFrom} onInput={(addedFrom) => props.onChange({ ...props.filters, addedFrom })} />
      <Input {...range()} label="To" end="last" value={props.filters.addedTo} onInput={(addedTo) => props.onChange({ ...props.filters, addedTo })} />
    </RangeField>
  );
}

export function SizeField(props: FieldsProps & { problems: FilterProblems }) {
  const range = () => ({ problem: props.problems.size, messageId: "filter-size-message", type: "text" as const });
  return (
    <RangeField legend="Size" problem={props.problems.size} messageId="filter-size-message">
      <Input {...range()} label="At least" end="first" value={props.filters.minSize} onInput={(minSize) => props.onChange({ ...props.filters, minSize })} />
      <Input {...range()} label="At most" end="last" value={props.filters.maxSize} onInput={(maxSize) => props.onChange({ ...props.filters, maxSize })} />
      <Select<SizeUnit> label="Size unit" value={props.filters.unit} options={UNIT_OPTIONS} onChange={(unit) => props.onChange({ ...props.filters, unit })} />
    </RangeField>
  );
}
