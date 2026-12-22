// The sign-in sheet's live state: what was typed in the sign-in field the add
// dialog and the editor share, what the engine refused, the save that sends
// it, a saved sign-in whose download was not restarted, and a request that
// changed under what was typed.

import { type Accessor, createEffect, createMemo, createSignal, on } from "solid-js";

import type { EngineApi, JobView } from "../engine/rpc.gen";
import { blankDraft, type RequestDraft } from "../request/model";
import { type OptionField, type RequestRefusals, withoutRefusal } from "../request/refusal";
import { blankSignIn, isSignInComplete, type SignInDraft, signInParams } from "../request/signIn";
import type { Ask } from "./ask";
import { keepInPane } from "./focus";
import { restart, type SaveOutcome, saveSignIn, type SignInRefusal } from "./save";

export interface SignInFormProps {
  api: EngineApi;
  job: JobView;
  ask: Ask;
  /** `isSaved`: the credentials were saved, whether or not the download restarted. */
  onClose: (isSaved: boolean) => void;
}

export interface SignInForm {
  /** The request options the sign-in field reads; only its sign-in is ever set. */
  draft: Accessor<RequestDraft>;
  signIn: Accessor<SignInDraft>;
  refusals: Accessor<RequestRefusals>;
  /** A refusal that names no field, for the top of the sheet. */
  refusalText: Accessor<string | undefined>;
  /** The site's request changed while the sheet was open, and the typed secret was cleared. */
  isChanged: Accessor<boolean>;
  /** The engine's reason the download was not restarted once the sign-in was saved; then only the retry is left to do. */
  notRestarted: Accessor<string | undefined>;
  canSend: () => boolean;
  change: (change: Partial<RequestDraft>) => void;
  dropRefusal: (field: OptionField) => void;
  send: () => Promise<void>;
}

/** A blank sign-in of the first kind the server offers. */
const startOf = (ask: Ask): SignInDraft => ({ ...blankSignIn(), scheme: ask.kinds[0] ?? "password" });

/** What makes one request for a sign-in another: who receives it, who asked, what they call it, and what they take. */
const requestKey = (ask: Ask) => JSON.stringify([ask.receiver, ask.upgradedTo, ask.realm, ask.kinds, ask.isUnencrypted]);

/** Runs `onChange` each time the job fails asking for another sign-in than before. */
function watchRequest(props: SignInFormProps, onChange: () => void): void {
  const key = createMemo(() => requestKey(props.ask));
  createEffect(on(key, onChange, { defer: true }));
}

/** What is typed and the refusals any change of it makes stale. */
function createEntry(props: SignInFormProps) {
  const [signIn, setSignIn] = createSignal(startOf(props.ask));
  const [refusals, setRefusals] = createSignal<RequestRefusals>({});
  const [refusalText, setRefusalText] = createSignal<string>();
  const [isChanged, setChanged] = createSignal(false);
  const draft = (): RequestDraft => ({ ...blankDraft(), signIn: { kind: "set", value: signIn() } });
  const change = (update: Partial<RequestDraft>) => {
    if (update.signIn?.kind === "set") {
      setSignIn(update.signIn.value);
    }
    setRefusalText(undefined);
    setChanged(false);
  };
  watchRequest(props, () => {
    const kept = signIn();
    const scheme = props.ask.kinds.includes(kept.scheme) ? kept.scheme : startOf(props.ask).scheme;
    setSignIn({ ...kept, scheme, password: "", token: "" });
    setRefusals({});
    setChanged(true);
  });
  const dropRefusal = (field: OptionField) => setRefusals(withoutRefusal(refusals(), field));
  return { signIn, setSignIn, draft, refusals, setRefusals, refusalText, setRefusalText, isChanged, change, dropRefusal };
}

/** A refusal under the sign-in when it names the credentials, else at the top of the sheet. */
function showRefusal(entry: ReturnType<typeof createEntry>, refusal: SignInRefusal): void {
  if ("refusals" in refusal) {
    entry.setRefusals(refusal.refusals);
  } else {
    entry.setRefusalText(refusal.text);
  }
}

export function createSignInForm(props: SignInFormProps): SignInForm {
  const opener = document.activeElement;
  const entry = createEntry(props);
  const [notRestarted, setNotRestarted] = createSignal<string>();
  const [isSending, setSending] = createSignal(false);
  const isPermitted = () => entry.signIn().allowUnencrypted || !props.ask.isUnencrypted;
  const isReady = () => notRestarted() !== undefined || (isSignInComplete(entry.signIn()) && isPermitted());
  const canSend = () => isReady() && !isSending();
  const settle = (outcome: SaveOutcome) => {
    if (outcome.step === "restarted") {
      props.onClose(true);
      keepInPane(opener);
    } else if (outcome.step === "refused") {
      showRefusal(entry, outcome.refusal);
    } else {
      entry.setSignIn(startOf(props.ask));
      setNotRestarted(outcome.reason);
    }
  };
  const save = async () => {
    const credentials = signInParams(entry.signIn());
    const isSaved = notRestarted() !== undefined;
    return isSaved || credentials === undefined ? restart(props.api, props.job.id) : saveSignIn(props.api, props.job.id, credentials);
  };
  const send = async () => {
    if (canSend()) {
      setSending(true);
      const outcome = await save();
      setSending(false);
      settle(outcome);
    }
  };
  const { draft, signIn, refusals, refusalText, isChanged, change, dropRefusal } = entry;
  return { draft, signIn, refusals, refusalText, isChanged, notRestarted, canSend, change, dropRefusal, send };
}
