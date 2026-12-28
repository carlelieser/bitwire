// The status bar's speed limit control (FEATURES §5 "Status bar"): a popover
// with Unlimited, the presets, and a custom value.

import { Check } from "lucide-solid";
import { createSignal, For } from "solid-js";

import { Button, Popover, toasts } from "../components";
import { reasonOf, withoutStop } from "../engine/errors";
import { message, sentence } from "../i18n";
import { createLimitForm } from "./createLimitForm";
import { LimitFields } from "./LimitFields";
import { limitRefusal } from "./refusal";
import { formatRate } from "./rate";
import type { SpeedLimit } from "./speedLimit";
import "./limits.css";

interface Choice {
  rate: number | null;
  label: string;
}

const choicesOf = (presets: readonly number[]): Choice[] => [null, ...presets].map((rate) => ({ rate, label: formatRate(rate) }));

function moveFocus(event: KeyboardEvent & { currentTarget: HTMLElement }): void {
  const step = event.key === "ArrowDown" ? 1 : event.key === "ArrowUp" ? -1 : 0;
  if (step === 0) {
    return;
  }
  event.preventDefault();
  const radios = [...event.currentTarget.querySelectorAll<HTMLElement>('[role="radio"]')];
  const at = radios.findIndex((radio) => radio === document.activeElement);
  radios[(at + step + radios.length) % radios.length]?.focus();
}

export function StatusLimit(props: { limit: SpeedLimit; isDimmed: boolean }) {
  const [isOpen, setOpen] = createSignal(false);
  const set = (rate: number | null) =>
    props.limit.set(rate).then(
      () => setOpen(false),
      (error: unknown) => void toasts.show({ message: sentence("limits-set-failed", { reason: withoutStop(limitRefusal(error) ?? reasonOf(error)) }) }),
    );
  const form = createLimitForm({ initial: props.limit.current, apply: props.limit.set, onDone: () => setOpen(false) });
  const current = () => props.limit.current();
  return (
    <Popover
      label={message("limits-speed-limit")}
      isOpen={isOpen()}
      isDisabled={props.isDimmed || current() === undefined}
      onOpenChange={setOpen}
      trigger={<>{message("limits-speed-limit-status", { rate: formatRate(current() ?? null) })}</>}
    >
      <div class="limit-choices" role="radiogroup" aria-label={message("limits-speed-limit")} onKeyDown={moveFocus}>
        <For each={choicesOf(props.limit.presets())}>
          {(choice) => (
            <button type="button" role="radio" aria-checked={current() === choice.rate} class="bw-menu-item limit-choice" onClick={() => void set(choice.rate)}>
              <span class="limit-choice-mark">{current() === choice.rate ? <Check size={14} stroke-width={1.75} aria-hidden={true} /> : null}</span>
              {choice.label}
            </button>
          )}
        </For>
      </div>
      <div class="limit-custom">
        <LimitFields form={form} idPrefix="status-limit" label={message("limits-custom")}>
          <Button variant="primary" disabled={!form.canSubmit()} onClick={() => void form.submit()}>
            {message("limits-set-limit")}
          </Button>
        </LimitFields>
      </div>
    </Popover>
  );
}
