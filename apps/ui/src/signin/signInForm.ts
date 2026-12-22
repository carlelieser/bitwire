// The sign-in sheet's live state: what was typed, whether the person allowed an
// unencrypted link, what the engine refused, and the save that sends it.

import { type Accessor, createSignal } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { Ask, CredentialKind } from "./ask";
import { type CredentialDraft, credentialsOf, EMPTY_DRAFT, isFilled } from "./credentialDraft";
import type { CredentialRefusal } from "./credentialRefusal";
import { keepInPane } from "./focus";
import { saveSignIn } from "./save";

export interface SignInFormProps {
  api: EngineApi;
  job: JobView;
  ask: Ask;
  onClose: () => void;
}

export interface SignInForm {
  /** The kind chosen among those offered. */
  kind: Accessor<CredentialKind>;
  choose: (kind: CredentialKind) => void;
  draft: Accessor<CredentialDraft>;
  isAllowed: Accessor<boolean>;
  refusal: Accessor<CredentialRefusal | undefined>;
  canSend: () => boolean;
  edit: (change: Partial<CredentialDraft>) => void;
  allow: (isChecked: boolean) => void;
  send: () => Promise<void>;
}

export function createSignInForm(props: SignInFormProps): SignInForm {
  const opener = document.activeElement;
  const [chosen, choose] = createSignal<CredentialKind>();
  const kind = () => {
    const picked = chosen();
    return picked !== undefined && props.ask.kinds.includes(picked) ? picked : (props.ask.kinds[0] ?? "password");
  };
  const [draft, setDraft] = createSignal<CredentialDraft>(EMPTY_DRAFT);
  const [isAllowed, setAllowed] = createSignal(false);
  const [refusal, setRefusal] = createSignal<CredentialRefusal>();
  const [isSending, setSending] = createSignal(false);
  const canSend = () => isFilled(kind(), draft()) && (isAllowed() || !props.ask.isUnencrypted) && !isSending();
  const edit = (change: Partial<CredentialDraft>) => {
    setDraft({ ...draft(), ...change });
    setRefusal(undefined);
  };
  const allow = (isChecked: boolean) => {
    setAllowed(isChecked);
    setRefusal(undefined);
  };
  const send = async () => {
    if (!canSend()) {
      return;
    }
    setSending(true);
    const refused = await saveSignIn(props.api, props.job.id, credentialsOf(kind(), draft(), isAllowed()));
    setSending(false);
    if (refused === undefined) {
      props.onClose();
      keepInPane(opener);
    } else {
      setRefusal(refused);
    }
  };
  return { kind, choose, draft, isAllowed, refusal, canSend, edit, allow, send };
}
