// The Advanced disclosure of one row (FEATURES §5 "Add dialog"): connections,
// speed limit, headers, cookies, user agent, referrer.

import { Disclosure } from "../components";
import { AdvancedFields, ConnectionsField } from "../request/AdvancedFields";
import { DownloadLimitField } from "../request/DownloadLimitField";
import type { AddForm } from "./form";
import type { AdvancedState } from "./advanced";
import type { Entry } from "./model";

export interface AdvancedSectionProps {
  form: AddForm;
  entry: Entry;
  state: AdvancedState;
  fallback: number | undefined;
}

/** Open while the engine's refusal sits in it, so the message is not hidden. */
export function AdvancedSection(props: AdvancedSectionProps) {
  const isRefused = () => Object.keys(props.entry.refusals).length > 0;
  const fields = () => ({
    draft: props.entry.request,
    refusals: props.entry.refusals,
    onChange: (change: Parameters<AddForm["changeRequest"]>[1]) => props.form.changeRequest(props.entry.input, change),
    onEdit: (field: Parameters<AddForm["edited"]>[1]) => props.form.edited(props.entry.input, field),
  });
  return (
    <Disclosure title="Advanced" isOpen={props.state.isOpen() || isRefused()} onToggle={props.state.toggle}>
      <ConnectionsField {...fields()} fallback={props.fallback} />
      <DownloadLimitField {...fields()} />
      <AdvancedFields {...fields()} />
    </Disclosure>
  );
}
