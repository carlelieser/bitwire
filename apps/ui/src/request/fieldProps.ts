// What the Advanced section's fields take, in the add dialog and the editor.

import type { OptionField, RequestRefusals } from "./refusal";
import type { RequestDraft, SavedRequest } from "./model";

export interface RequestFieldsProps {
  draft: RequestDraft;
  /** What the job has saved; absent when adding. */
  saved?: SavedRequest | undefined;
  refusals: RequestRefusals;
  /** The link the options go with: only its scheme is read, to tell whether a sign-in would cross the network unencrypted. */
  input?: string | undefined;
  onChange: (change: Partial<RequestDraft>) => void;
  /** The site the link moved to since the sign-in was typed, which it was not typed for. */
  linkMovedTo?: string | undefined;
  /** Focus left the sign-in fields. */
  onSignInDone?: () => void;
  /** Lets a stale refusal go when its field is edited. */
  onEdit: (field: OptionField) => void;
  /** What the job's own limit or connections became elsewhere since the person typed over them, in words. */
  movedTo?: Partial<Record<"connections" | "downloadLimit", string>>;
}
