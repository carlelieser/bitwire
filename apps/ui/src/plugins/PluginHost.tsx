// The window's plugin sheets: the form a plugin showed or a job asked, and
// the sheet that waits for a sign-in in the browser (FEATURES §5 "Plugins").

import { createSignal, onCleanup, Show } from "solid-js";

import { Button, ConfirmDialog, Prose, Sheet } from "../components";
import { sentence } from "../i18n";
import { startForm } from "./form";
import type { Plugins } from "./context";
import { PluginFormSheet } from "./PluginFormSheet";
import type { OpenForm, PluginRunner } from "./runner";
import type { AskedLink, OpenSignIn } from "./signIns";
import { FormSession } from "./session";

const FORM_CHANGES: ReadonlySet<string> = new Set(["enabled", "disabled", "uninstalled"]);

function FormHost(props: { plugins: Plugins; runner: PluginRunner; open: OpenForm }) {
  const session = new FormSession({
    gateway: props.plugins.gateway,
    scheduler: props.plugins.scheduler,
    pluginId: props.open.pluginId,
    surface: "form",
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
    <Sheet title={sentence("plugins-sign-in-title", { plugin: props.signIn.pluginName })} fromPlugin={props.signIn.pluginName} isOpen={true} width={440} onClose={props.onCancel} footer={<Button onClick={props.onCancel}>Cancel</Button>}>
      <p class="plugin-message" aria-busy={true}>
        <Prose text={sentence("plugins-sign-in-waiting", { plugin: props.signIn.pluginName })} />
      </p>
    </Sheet>
  );
}

/** Names where a plugin's link goes before it opens (FEATURES §5 "Plugins"). */
function LinkQuestion(props: { link: AskedLink; onOpen: () => void; onCancel: () => void }) {
  const plugin = () => props.link.pluginName;
  const title = () => sentence(props.link.signIn === undefined ? "plugins-link-title" : "plugins-sign-in-question-title", { plugin: plugin() });
  return <ConfirmDialog title={title()} fromPlugin={plugin()} body={sentence("plugins-link-body", { plugin: plugin(), place: props.link.place })} keep="Cancel" confirm="Open" confirmVariant="primary" isHeld={true} onClose={props.onCancel} onConfirm={props.onOpen} />;
}

export function PluginHost(props: { plugins: Plugins; runner: PluginRunner }) {
  const [form, setForm] = createSignal(props.runner.form);
  const [signIn, setSignIn] = createSignal(props.runner.signIn);
  const [link, setLink] = createSignal(props.runner.link);
  onCleanup(
    props.runner.subscribe(() => {
      setForm(props.runner.form);
      setSignIn(props.runner.signIn);
      setLink(props.runner.link);
    }),
  );
  onCleanup(props.plugins.gateway.listen((event) => props.runner.heard(event)));
  return (
    <>
      <Show when={form()} keyed>
        {(open) => <FormHost plugins={props.plugins} runner={props.runner} open={open} />}
      </Show>
      <Show when={link() === undefined ? signIn() : undefined} keyed>
        {(open) => <SignInSheet signIn={open} onCancel={() => props.runner.closeSignIn(open.signInId)} />}
      </Show>
      <Show when={link()} keyed>
        {(asked) => <LinkQuestion link={asked} onOpen={() => props.runner.confirmLink()} onCancel={() => props.runner.cancelLink()} />}
      </Show>
    </>
  );
}
