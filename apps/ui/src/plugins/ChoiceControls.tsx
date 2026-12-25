// `select` and `multiselect` (FEATURES §5 "Plugins"): fixed choices, or an
// option source's, which load with a line saying so and fail with **Retry**.

import { createMemo, createSignal, For, type JSX, Show } from "solid-js";

import { Checkbox, PluginText, Prose, Select } from "../components";
import { sentence, valueRun } from "../i18n";
import type { ControlProps } from "./PluginField";
import type { Choice } from "./schema";

/** Up to this many choices show as checkboxes; more get a filter above them. */
export const CHECKBOX_CHOICES = 6;

const NOTHING_CHOSEN = "";

function choicesOf(props: ControlProps): Choice[] | undefined {
  const field = props.field;
  if (field.type !== "select" && field.type !== "multiselect") {
    return undefined;
  }
  if (field.options.kind === "fixed") {
    return field.options.choices;
  }
  return props.options?.kind === "loaded" ? props.options.choices : undefined;
}

/** What a source shows while its choices are not there: loading, or the failure and **Retry**. */
function SourceState(props: ControlProps & { children: JSX.Element }) {
  return (
    <Show when={choicesOf(props)} fallback={<Pending {...props} />}>
      {props.children}
    </Show>
  );
}

function Pending(props: ControlProps) {
  const failure = () => (props.options?.kind === "failed" ? props.options.reason : undefined);
  return (
    <Show
      when={failure()}
      fallback={
        <p class="bw-field-message plugin-loading" aria-busy={true}>
          Loading choices…
        </p>
      }
    >
      {(reason) => (
        <p class="bw-field-message plugin-failed" data-severity="danger" role="alert">
          <Prose text={sentence("plugins-choices-failed", { reason: reason() })} />{" "}
          <button type="button" class="bw-link-button" disabled={props.isDisabled} onClick={() => props.onRetry()}>
            Retry
          </button>
        </p>
      )}
    </Show>
  );
}

/** `select`: one of the choices; until one is chosen it reads "Choose…". */
export function ChoiceControl(props: ControlProps) {
  const options = () => {
    const choices = choicesOf(props) ?? [];
    const isChosen = typeof props.value === "string" && props.value !== NOTHING_CHOSEN;
    return isChosen ? choices : [{ value: NOTHING_CHOSEN, label: props.field.placeholder ?? "Choose…" }, ...choices];
  };
  return (
    <SourceState {...props}>
      <Select
        id={props.inputId}
        label={props.field.label}
        value={typeof props.value === "string" ? props.value : NOTHING_CHOSEN}
        options={options()}
        disabled={props.isDisabled}
        describedBy={props.describedBy}
        invalid={props.isInvalid}
        isIsolated={true}
        onChange={(value) => props.onChange(value === NOTHING_CHOSEN ? undefined : value)}
      />
    </SourceState>
  );
}

/** `multiselect`: checkboxes; past six choices, a filter over a scrolling list of them. */
export function MultiChoiceControl(props: ControlProps) {
  const [filter, setFilter] = createSignal("");
  const chosen = () => (Array.isArray(props.value) ? (props.value as string[]) : []);
  const all = () => choicesOf(props) ?? [];
  const shown = createMemo(() => all().filter((choice) => choice.label.toLowerCase().includes(filter().trim().toLowerCase())));
  const toggle = (value: string, isOn: boolean) => props.onChange(isOn ? [...chosen(), value] : chosen().filter((each) => each !== value));
  return (
    <SourceState {...props}>
      <div class="plugin-choices" role="group" aria-label={props.field.label} aria-describedby={props.describedBy} aria-invalid={props.isInvalid}>
        <span class="plugin-group-label" aria-hidden={true}>
          <PluginText text={props.field.label} />
        </span>
        <Show when={all().length > CHECKBOX_CHOICES}>
          <input class="bw-input" type="search" placeholder="Filter" aria-label={`Filter ${props.field.label}`} value={filter()} onInput={(event) => setFilter(event.currentTarget.value)} />
        </Show>
        <div class="plugin-choice-list" data-is-scrolling={all().length > CHECKBOX_CHOICES}>
          <For each={shown()}>{(choice) => <Checkbox label={valueRun(choice.label)} isChecked={chosen().includes(choice.value)} disabled={props.isDisabled} onChange={(isOn) => toggle(choice.value, isOn)} />}</For>
        </div>
      </div>
    </SourceState>
  );
}
