// A job's own speed limit, in the add dialog's Advanced section and as the
// editor's own field (FEATURES §5 "Advanced"): the shared switch, number, and
// unit of the queue sheet, read as no limit of its own while off.

import { createUniqueId, Show } from "solid-js";

import { FieldMessage } from "../components";
import { RateField } from "../limits/RateField";
import { isSameRate, type RateDraft } from "../limits/rateDraft";
import { movedHint } from "./AdvancedFields";
import type { RequestFieldsProps } from "./fieldProps";
import { downloadLimitProblem } from "./model";

const OFF_HINT = "No limit of its own";
const ON_HINT = "The tightest of this, its queue's, and the engine's limit applies.";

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
      <label for={id}>Speed limit</label>
      <RateField id={id} label="Speed limit" draft={limit()} isInvalid={problem() !== undefined} describedBy={`${id}-message`} onEdit={change} onCommit={change} />
      <Show when={problem()} fallback={<FieldMessage id={`${id}-message`} severity="info" text={hint()} />}>
        {(text) => <FieldMessage id={`${id}-message`} severity="danger" text={text()} />}
      </Show>
    </div>
  );
}
