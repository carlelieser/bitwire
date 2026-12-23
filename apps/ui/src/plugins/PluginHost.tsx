// The window's plugin sheets: the form a plugin showed or a job asked, and
// the sheet that waits for a sign-in in the browser (FEATURES §5 "Plugins").

import { createSignal, onCleanup, Show } from "solid-js";

import { Button, Sheet } from "../components";
import { startForm } from "./form";
import type { Plugins } from "./context";
import { PluginFormSheet } from "./PluginFormSheet";
import type { OpenForm, OpenSignIn, PluginRunner } from "./runner";
import { FormSession } from "./session";

const FORM_CHANGES: ReadonlySet<string> = new Set(["enabled", "disabled", "uninstalled"]);

function FormHost(props: { plugins: Plugins; runner: PluginRunner; open: OpenForm }) {
  const session = new FormSession({
    gateway: props.plugins.gateway,
    scheduler: props.plugins.scheduler,
    pluginId: props.open.pluginId,
    form: startForm(props.open.form.fields),
    jobIds: props.open.jobIds,
    send: props.open.send,
    onEffects: (effects) => void props.runner.perform(effects, props.open),
    onSent: () => props.runner.closeForm(),
  });
  onCleanup(
    props.plugins.gateway.listen((event) => {
      if (event.id === props.open.pluginId && FORM_CHANGES.has(event.change)) {
        session.pluginChanged(event.change as "enabled" | "disabled" | "uninstalled");
      }
    }),
  );
  return <PluginFormSheet pluginName={props.open.pluginName} title={props.open.form.title} message={props.open.form.message} submitLabel={props.open.form.submit} session={session} idPrefix={`plugin-form-${props.open.key}`} onClose={() => props.runner.closeForm()} />;
}

function SignInSheet(props: { signIn: OpenSignIn; onCancel: () => void }) {
  return (
    <Sheet title={`Sign in to ${props.signIn.pluginName}`} isOpen={true} width={440} onClose={props.onCancel} footer={<Button onClick={props.onCancel}>Cancel</Button>}>
      <p class="plugin-message" aria-busy={true}>
        Finish signing in to {props.signIn.pluginName} in your browser.
      </p>
    </Sheet>
  );
}

export function PluginHost(props: { plugins: Plugins; runner: PluginRunner }) {
  const [form, setForm] = createSignal(props.runner.form);
  const [signIn, setSignIn] = createSignal(props.runner.signIn);
  onCleanup(
    props.runner.subscribe(() => {
      setForm(props.runner.form);
      setSignIn(props.runner.signIn);
    }),
  );
  onCleanup(props.plugins.gateway.listen((event) => props.runner.heard(event)));
  return (
    <>
      <Show when={form()} keyed>
        {(open) => <FormHost plugins={props.plugins} runner={props.runner} open={open} />}
      </Show>
      <Show when={signIn()} keyed>
        {(open) => <SignInSheet signIn={open} onCancel={() => props.runner.closeSignIn()} />}
      </Show>
    </>
  );
}
