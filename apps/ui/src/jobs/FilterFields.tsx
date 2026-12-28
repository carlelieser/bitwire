import { type JSX, Show } from "solid-js";

import { Checkbox, FieldMessage, Select, type SelectOption } from "../components";
import { type FilterProblem, type FilterProblems, type JobFilters, type RangeEnd, SIZE_UNITS, type SizeUnit } from "./filters";
import { message } from "../i18n";
import type { CategoryItem } from "../categories/list";
import { STATE_ORDER } from "../sidebar/views";
import { viewLabel, type ViewState } from "./format";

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
      <legend>{message("jobs-column-state")}</legend>
      {STATE_ORDER.map((state) => (
        <Checkbox label={viewLabel(state)} isChecked={props.filters.states.includes(state)} onChange={(isOn) => props.onChange({ ...props.filters, states: toggled(props.filters.states, state, isOn) })} />
      ))}
    </fieldset>
  );
}

/** The select's choice for no queue filter: an empty value is no choice to it. */
const ANY_QUEUE = "any";

export function QueueField(props: FieldsProps & { queues: ReadonlyMap<string, string> }) {
  const options = () => [{ value: ANY_QUEUE, label: message("jobs-filter-any-queue") }, ...[...props.queues].map(([value, label]) => ({ value, label }))];
  const choose = (value: string) => props.onChange({ ...props.filters, queue: value === ANY_QUEUE ? "" : value });
  return (
    <div class="bw-field">
      <label for="filter-queue">{message("jobs-column-queue")}</label>
      <Select id="filter-queue" label={message("jobs-column-queue")} value={props.filters.queue === "" ? ANY_QUEUE : props.filters.queue} options={options()} onChange={choose} />
    </div>
  );
}

const ANY_CATEGORY = "any";

export function CategoryField(props: FieldsProps & { categories: readonly CategoryItem[] }) {
  const options = () => [{ value: ANY_CATEGORY, label: message("jobs-filter-any-category") }, ...props.categories.map(({ id, name }) => ({ value: id, label: name }))];
  const choose = (value: string) => props.onChange({ ...props.filters, category: value === ANY_CATEGORY ? "" : value });
  return (
    <div class="bw-field">
      <label for="filter-category">{message("jobs-column-category")}</label>
      <Select id="filter-category" label={message("jobs-column-category")} value={props.filters.category === "" ? ANY_CATEGORY : props.filters.category} options={options()} onChange={choose} />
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
    <RangeField legend={message("jobs-filter-date-added")} problem={props.problems.date} messageId="filter-date-message">
      <Input {...range()} label={message("jobs-filter-from")} end="first" value={props.filters.addedFrom} onInput={(addedFrom) => props.onChange({ ...props.filters, addedFrom })} />
      <Input {...range()} label={message("jobs-filter-to")} end="last" value={props.filters.addedTo} onInput={(addedTo) => props.onChange({ ...props.filters, addedTo })} />
    </RangeField>
  );
}

export function SizeField(props: FieldsProps & { problems: FilterProblems }) {
  const range = () => ({ problem: props.problems.size, messageId: "filter-size-message", type: "text" as const });
  return (
    <RangeField legend={message("jobs-filter-size")} problem={props.problems.size} messageId="filter-size-message">
      <Input {...range()} label={message("jobs-filter-at-least")} end="first" value={props.filters.minSize} onInput={(minSize) => props.onChange({ ...props.filters, minSize })} />
      <Input {...range()} label={message("jobs-filter-at-most")} end="last" value={props.filters.maxSize} onInput={(maxSize) => props.onChange({ ...props.filters, maxSize })} />
      <Select<SizeUnit> label={message("jobs-filter-size-unit")} value={props.filters.unit} options={UNIT_OPTIONS} onChange={(unit) => props.onChange({ ...props.filters, unit })} />
    </RangeField>
  );
}
