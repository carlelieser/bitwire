import { Disclosure } from "../components";
import { message } from "../i18n";
import { AdvancedFields, ConnectionsField } from "../request/AdvancedFields";
import { DownloadLimitField } from "../request/DownloadLimitField";
import { problemFields } from "../request/model";
import { revealOnChange } from "../request/reveal";
import type { AddForm } from "./form";
import type { AdvancedState } from "./advanced";
import { type Entry, isAwaitingSignIn } from "./model";

export interface AdvancedSectionProps {
  form: AddForm;
  entry: Entry;
  state: AdvancedState;
  fallback: number | undefined;
}

/** Opens on a refused or invalid option and stays open until the person closes it. */
export function AdvancedSection(props: AdvancedSectionProps) {
  const needsAttention = () => [...Object.keys(props.entry.refusals), ...problemFields(props.entry.request), ...(isAwaitingSignIn(props.entry) ? ["signIn"] : [])];
  revealOnChange(() => (needsAttention().length === 0 ? "" : `${props.entry.input} ${needsAttention().join()}`), props.state.reveal);
  const fields = () => ({
    draft: props.entry.request,
    input: props.entry.input,
    refusals: props.entry.refusals,
    onChange: (change: Parameters<AddForm["changeRequest"]>[1]) => props.form.changeRequest(props.entry.input, change),
    onSignInDone: () => props.form.signInDone(props.entry.input),
    onEdit: (field: Parameters<AddForm["edited"]>[1]) => props.form.edited(props.entry.input, field),
  });
  return (
    <Disclosure title={message("add-advanced")} isOpen={props.state.isOpen()} onToggle={props.state.toggle}>
      <ConnectionsField {...fields()} fallback={props.fallback} />
      <DownloadLimitField {...fields()} />
      <AdvancedFields {...fields()} />
    </Disclosure>
  );
}
