// The Advanced disclosure of one row (FEATURES §5 "Add dialog"): connections,
// speed limit, headers, cookies, user agent, referrer.

import { Disclosure } from "../components";
import { AdvancedFields, ConnectionsField } from "../request/AdvancedFields";
import { DownloadLimitField } from "../request/DownloadLimitField";
import { revealOnChange } from "../request/reveal";
import type { AddForm } from "./form";
import type { AdvancedState } from "./advanced";
import type { Entry } from "./model";

export interface AdvancedSectionProps {
  form: AddForm;
  entry: Entry;
  state: AdvancedState;
  fallback: number | undefined;
}

/** Opens when the engine's refusal of one of its options arrives or the person goes to a refused row, and stays open until the person closes it. */
export function AdvancedSection(props: AdvancedSectionProps) {
  const refused = () => Object.keys(props.entry.refusals);
  revealOnChange(() => (refused().length === 0 ? "" : `${props.entry.input} ${refused().join()}`), props.state.reveal);
  const fields = () => ({
    draft: props.entry.request,
    refusals: props.entry.refusals,
    onChange: (change: Parameters<AddForm["changeRequest"]>[1]) => props.form.changeRequest(props.entry.input, change),
    onEdit: (field: Parameters<AddForm["edited"]>[1]) => props.form.edited(props.entry.input, field),
  });
  return (
    <Disclosure title="Advanced" isOpen={props.state.isOpen()} onToggle={props.state.toggle}>
      <ConnectionsField {...fields()} fallback={props.fallback} />
      <DownloadLimitField {...fields()} />
      <AdvancedFields {...fields()} />
    </Disclosure>
  );
}
