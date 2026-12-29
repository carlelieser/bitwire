import { createEffect, createMemo, createUniqueId, type JSX, onMount, Show } from "solid-js";

import { Button, InlineAlert, Prose, Sheet, SheetDescription } from "../components";
import { endSentence } from "../engine/errors";
import type { Scheduler } from "../engine/scheduler";
import { type Words, message, sentence } from "../i18n";
import type { EngineApi, JobView } from "../engine/rpc.gen";
import { type Ask, askOf } from "./ask";
import { isComposingKey } from "../components/composition";
import { SignInOption } from "../request/SignInField";
import { createSignInForm, type SignInForm } from "./signInForm";
import { GateMessage, Receiver, Warnings } from "./SignInParts";
import "./signin.css";

export interface SignInProps {
  api: EngineApi;
  job: JobView;
  /** `isSaved`: the credentials were saved, whether or not the download restarted. */
  onClose: (isSaved: boolean) => void;
  scheduler?: Scheduler;
}

export function SignIn(props: SignInProps): JSX.Element {
  const isOffered = createMemo(() => askOf(props.job.error, props.job.input) !== undefined);
  // The job moved on (retried elsewhere): the sheet goes with the failure it answered.
  createEffect(() => !isOffered() && props.onClose(false));
  return <Show when={isOffered() ? askOf(props.job.error, props.job.input) : undefined}>{(ask) => <SignInSheet {...props} ask={ask()} />}</Show>;
}

function Entry(props: { ask: Ask; form: SignInForm; ids: { warning: string; gate: string } }): JSX.Element {
  const submitOnEnter = (event: KeyboardEvent) => {
    const isInField = event.target instanceof HTMLInputElement && event.target.classList.contains("bw-input");
    if (event.key === "Enter" && isInField && !isComposingKey(event)) {
      void props.form.send();
    }
  };
  return (
    <div class="signin-fields" onKeyDown={submitOnEnter}>
      <SignInOption
        draft={props.form.draft()}
        refusals={props.form.refusals()}
        input={props.ask.receiver}
        signInKinds={props.ask.kinds}
        httpWarningId={props.ids.warning}
        isSignInFirst
        onChange={props.form.change}
        onEdit={props.form.dropRefusal}
      />
      <GateMessage id={props.ids.gate} isShown={props.ask.isUnencrypted && !props.form.signIn().allowUnencrypted} />
    </div>
  );
}

/** Takes the focus from the fields it replaces so that the sheet keeps it. */
function NotRestarted(props: { text: Words }): JSX.Element {
  let box: HTMLDivElement | undefined;
  onMount(() => box?.focus());
  return (
    <div class="signin-notice" tabIndex={-1} ref={box}>
      <InlineAlert severity="danger"><Prose text={props.text} /></InlineAlert>
    </div>
  );
}

function SignInSheet(props: SignInProps & { ask: Ask }): JSX.Element {
  const form = createSignInForm(props);
  const ids = { warning: createUniqueId(), gate: createUniqueId() };
  const isSaved = () => form.notRestarted() !== undefined;
  const isGated = () => props.ask.isUnencrypted && !form.signIn().allowUnencrypted && !isSaved();
  const close = () => props.onClose(isSaved());
  const footer = (
    <>
      <Button onClick={close}>{message(isSaved() ? "signin-close" : "signin-cancel")}</Button>
      <Button variant="primary" disabled={!form.canSend()} describedBy={isGated() ? ids.gate : undefined} onClick={() => void form.send()}>
        {message(isSaved() ? "signin-retry" : "signin-submit")}
      </Button>
    </>
  );
  return (
    <Sheet title={message("signin-title")} width={480} isOpen={true} onClose={close} footer={footer}>
      <Show when={form.refusalText()}>{(text) => <InlineAlert severity="danger">{text()}</InlineAlert>}</Show>
      <Show when={form.isChanged()}>
        <InlineAlert severity="warning">{message("signin-request-changed")}</InlineAlert>
      </Show>
      <Show when={form.notRestarted()}>{(reason) => <NotRestarted text={notRestartedText(reason())} />}</Show>
      <SheetDescription>
        <Receiver ask={props.ask} />
        <Warnings ask={props.ask} id={ids.warning} />
      </SheetDescription>
      <Show when={!isSaved()}>
        <Entry ask={props.ask} form={form} ids={ids} />
      </Show>
    </Sheet>
  );
}

const notRestartedText = (reason: string) => sentence("signin-not-restarted", { reason: endSentence(reason) });
