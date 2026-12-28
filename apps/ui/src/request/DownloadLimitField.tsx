// Reads as no limit of its own while off (FEATURES §5 "Advanced").

import { createUniqueId, Show } from "solid-js";

import { FieldMessage } from "../components";
import { RateField } from "../limits/RateField";
import { message } from "../i18n";
import { isSameRate, type RateDraft } from "../limits/rateDraft";
import { movedHint } from "./AdvancedFields";
import type { RequestFieldsProps } from "./fieldProps";
import { downloadLimitProblem } from "./model";

const OFF_HINT = message("request-off-hint");
const ON_HINT = message("request-on-hint");

export function DownloadLimitField(props: RequestFieldsProps) {
  const id = createUniqueId();
  const limit = () => props.draft.downloadLimit;
  const problem = () => props.refusals.downloadLimit?.text ?? downloadLimitProblem(props.draft);
  const moved = () => props.movedTo?.downloadLimit;
  const hint = () => (moved() === undefined ? (limit().isOn ? ON_HINT : OFF_HINT) : movedHint(moved() ?? ""));
  /** Leaving the number without typing is not a change, so a refusal stays. */
  const change = (next: RateDraft) => {
    if (!isSameRate(next, limit())) {
      props.onChange({ downloadLimit: next });
      props.onEdit("downloadLimit");
    }
  };
  return (
    <div class="bw-field">
      <label for={id}>{message("request-speed-limit-label")}</label>
      <RateField id={id} label={message("request-speed-limit-label")} draft={limit()} isInvalid={problem() !== undefined} describedBy={`${id}-message`} onEdit={change} onCommit={change} />
      <Show when={problem()} fallback={<FieldMessage id={`${id}-message`} severity="info" text={hint()} />}>
        {(text) => <FieldMessage id={`${id}-message`} severity="danger" text={text()} />}
      </Show>
    </div>
  );
}
