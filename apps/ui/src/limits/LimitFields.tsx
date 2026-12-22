import { type JSX, onMount, Show } from "solid-js";

import { FieldMessage, InlineAlert, Select } from "../components";
import { RATE_UNITS, type RateUnit } from "./entry";
import type { LimitForm } from "./createLimitForm";
import "./limits.css";

const MESSAGE_ID = "limit-message";

/** The amount and unit of a speed limit, with what is wrong with them. */
export function LimitFields(props: { form: LimitForm; idPrefix: string; label: string; isAutofocus?: boolean; children?: JSX.Element }) {
  let input: HTMLInputElement | undefined;
  onMount(() => {
    if (props.isAutofocus === true) {
      input?.focus();
      input?.select();
    }
  });
  const form = () => props.form;
  const problem = () => {
    const entry = form().entry();
    const refusal = form().refusal();
    if (refusal?.kind === "field") {
      return refusal.text;
    }
    return entry.kind === "invalid" ? entry.message : undefined;
  };
  const inputId = () => `${props.idPrefix}-amount`;
  return (
    <form
      class="limit-form"
      onSubmit={(event) => {
        event.preventDefault();
        void form().submit();
      }}
    >
      <div class="bw-field">
        <label for={inputId()}>{props.label}</label>
        <div class="limit-amount">
          <input
            ref={input}
            id={inputId()}
            class="bw-input numeric"
            type="text"
            inputmode="decimal"
            placeholder="5"
            autocomplete="off"
            value={form().amount()}
            aria-invalid={problem() !== undefined}
            aria-describedby={problem() === undefined ? undefined : MESSAGE_ID}
            onInput={(event) => form().setAmount(event.currentTarget.value)}
          />
          <Select<RateUnit> label="Unit" value={form().unit()} options={[...RATE_UNITS]} onChange={form().setUnit} />
        </div>
        <Show when={problem()}>{(text) => <FieldMessage id={MESSAGE_ID} severity="danger" text={text()} />}</Show>
      </div>
      <Show when={form().refusal()?.kind === "form" && form().refusal()}>
        {(refusal) => <InlineAlert severity="danger">{refusal().text}</InlineAlert>}
      </Show>
      {props.children}
    </form>
  );
}
