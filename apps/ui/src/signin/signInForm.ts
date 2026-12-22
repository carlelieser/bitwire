// The sign-in sheet's live state: what was typed, whether the person allowed an
// unencrypted link, what the engine refused, the save that sends it, and a
// saved sign-in whose download was not restarted.

import { type Accessor, createEffect, createMemo, createSignal, on } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import type { Ask, CredentialKind } from "./ask";
import { type CredentialDraft, credentialsOf, EMPTY_DRAFT, isFilled } from "./credentialDraft";
import type { CredentialRefusal } from "./credentialRefusal";
import { keepInPane } from "./focus";
import { restart, type SaveOutcome, saveSignIn } from "./save";

export interface SignInFormProps {
  api: EngineApi;
  job: JobView;
  ask: Ask;
  /** `isSaved`: the credentials were saved, whether or not the download restarted. */
  onClose: (isSaved: boolean) => void;
}

export interface SignInForm {
  /** The kind chosen among those offered. */
  kind: Accessor<CredentialKind>;
  choose: (kind: CredentialKind) => void;
  draft: Accessor<CredentialDraft>;
  isAllowed: Accessor<boolean>;
  refusal: Accessor<CredentialRefusal | undefined>;
  /** The site's request changed while the sheet was open, and the typed secret was cleared. */
  isChanged: Accessor<boolean>;
  /** The engine's reason the download was not restarted once the sign-in was saved; then only the retry is left to do. */
  notRestarted: Accessor<string | undefined>;
  canSend: () => boolean;
  edit: (change: Partial<CredentialDraft>) => void;
  allow: (isChecked: boolean) => void;
  send: () => Promise<void>;
}

/** The kind chosen, kept to those the server offers. */
function createKindChoice(props: SignInFormProps) {
  const [chosen, choose] = createSignal<CredentialKind>();
  const kind = (): CredentialKind => {
    const picked = chosen();
    return picked !== undefined && props.ask.kinds.includes(picked) ? picked : (props.ask.kinds[0] ?? "password");
  };
  return { kind, choose };
}

/** What is typed and allowed, and the refusal that any change clears. */
function createEntry() {
  const [draft, setDraft] = createSignal<CredentialDraft>(EMPTY_DRAFT);
  const [isAllowed, setAllowed] = createSignal(false);
  const [refusal, setRefusal] = createSignal<CredentialRefusal>();
  const edit = (change: Partial<CredentialDraft>) => {
    setDraft({ ...draft(), ...change });
    setRefusal(undefined);
  };
  const allow = (isChecked: boolean) => {
    setAllowed(isChecked);
    setRefusal(undefined);
  };
  return {
    draft,
    isAllowed,
    refusal,
    edit,
    allow,
    setRefusal,
    clear: () => setDraft(EMPTY_DRAFT),
    clearSecrets: () => setDraft({ ...draft(), password: "", token: "" }),
  };
}

/** What makes one request for a sign-in another: who receives it, who asked, what they call it, and what they take. */
const requestKey = (ask: Ask) => JSON.stringify([ask.receiver, ask.upgradedTo, ask.realm, ask.kinds, ask.isUnencrypted]);

/** Runs `onChange` each time the job fails asking for another sign-in than before. */
function watchRequest(props: SignInFormProps, onChange: () => void): void {
  const key = createMemo(() => requestKey(props.ask));
  createEffect(on(key, onChange, { defer: true }));
}

export function createSignInForm(props: SignInFormProps): SignInForm {
  const opener = document.activeElement;
  const { kind, choose } = createKindChoice(props);
  const { draft, isAllowed, refusal, edit: change, allow, setRefusal, clear, clearSecrets } = createEntry();
  const [isChanged, setChanged] = createSignal(false);
  watchRequest(props, () => {
    clearSecrets();
    setRefusal(undefined);
    setChanged(true);
  });
  const edit = (update: Partial<CredentialDraft>) => {
    change(update);
    setChanged(false);
  };
  const [notRestarted, setNotRestarted] = createSignal<string>();
  const [isSending, setSending] = createSignal(false);
  const isPermitted = () => isAllowed() || !props.ask.isUnencrypted;
  const isReady = () => notRestarted() !== undefined || (isFilled(kind(), draft()) && isPermitted());
  const canSend = () => isReady() && !isSending();
  const settle = (outcome: SaveOutcome) => {
    if (outcome.step === "restarted") {
      props.onClose(true);
      keepInPane(opener);
    } else if (outcome.step === "refused") {
      setRefusal(outcome.refusal);
    } else {
      clear();
      setNotRestarted(outcome.reason);
    }
  };
  const save = () => (notRestarted() === undefined ? saveSignIn(props.api, props.job.id, credentialsOf(kind(), draft(), isAllowed())) : restart(props.api, props.job.id));
  const send = async () => {
    if (canSend()) {
      setSending(true);
      const outcome = await save();
      setSending(false);
      settle(outcome);
    }
  };
  return { kind, choose, draft, isAllowed, refusal, isChanged, notRestarted, canSend, edit, allow, send };
}
