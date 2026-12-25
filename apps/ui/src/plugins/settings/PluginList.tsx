// Settings → Plugins: **Install from file…** and the installed plugins, each
// with its status and switch (FEATURES §5 "Plugins").

import "./pluginSettings.css";

import { Puzzle } from "lucide-solid";
import { createSignal, For, Match, Show, Switch as Branch } from "solid-js";

import { Button, FieldMessage, InlineAlert, PluginText, Prose, Switch, toasts } from "../../components";
import { endSentence, withoutStop } from "../../engine/errors";
import { message, sentence, type Words } from "../../i18n";
import type { Picked } from "../../shell";
import type { Plugins } from "../context";
import type { PluginEntry } from "../contributions";
import { pluginReason } from "../pluginText";
import type { PluginInspectResult } from "../wire";
import { fileName, InstallReview, reviewOf } from "./InstallReview";
import { PublisherLine, trustOf } from "./PublisherBadge";
import { statusRow } from "./rows";

export interface PluginListProps {
  plugins: Plugins;
  choosePackage: () => Promise<Picked | null>;
  onOpen: (pluginId: string) => void;
  toggle: ReturnType<typeof createToggle>;
}

/** Turns a plugin on or off; a refusal says why in a toast. */
export function createToggle(plugins: Plugins, toast: (message: Words) => void) {
  const [pending, setPending] = createSignal<ReadonlySet<string>>(new Set());
  const toggle = async (entry: PluginEntry, isOn: boolean) => {
    setPending((ids) => new Set([...ids, entry.plugin.id]));
    try {
      await (isOn ? plugins.gateway.enable(entry.plugin.id) : plugins.gateway.disable(entry.plugin.id));
    } catch (error: unknown) {
      toast(sentence(isOn ? "plugins-turn-on-failed" : "plugins-turn-off-failed", { plugin: entry.plugin.name, reason: withoutStop(pluginReason(error)) }));
    } finally {
      setPending((ids) => new Set([...ids].filter((id) => id !== entry.plugin.id)));
    }
  };
  return { isPending: (id: string) => pending().has(id), toggle };
}

function Row(props: { plugins: Plugins; entry: PluginEntry; toggle: ReturnType<typeof createToggle>; onOpen: () => void }) {
  const status = () => statusRow(props.entry.plugin);
  const noteId = () => `plugin-note-${props.entry.plugin.id}`;
  return (
    <li class="plugin-list-row">
      <Puzzle size={20} stroke-width={1.75} aria-hidden={true} />
      <div class="plugin-list-text">
        <button type="button" class="bw-link-button plugin-list-name" aria-describedby={status().note === undefined ? undefined : noteId()} onClick={() => props.onOpen()}>
          <PluginText text={props.entry.plugin.name} />
        </button>
        <span class="plugin-list-meta">
          {props.entry.plugin.version}
          {props.entry.plugin.publisher === undefined ? "" : " · "}
          <PublisherLine publisher={props.entry.plugin.publisher?.name} trust={trustOf(props.entry.plugin)} />
        </span>
        <Show when={status().note}>{(note) => <FieldMessage id={noteId()} severity={note().severity} text={note().text} />}</Show>
      </div>
      <Show when={props.plugins.gateway.has("toggle")}>
        <Switch label={sentence("plugins-turn-on-label", { plugin: props.entry.plugin.name })} isOn={status().isOn} disabled={status().isSwitchDisabled || props.toggle.isPending(props.entry.plugin.id)} onChange={(isOn) => void props.toggle.toggle(props.entry, isOn)} />
      </Show>
    </li>
  );
}

/** **Install from file…**: the chosen package is read with `plugin.inspect` and reviewed; nothing installs until **Install**. */
function InstallButton(props: { plugins: Plugins; choosePackage: () => Promise<Picked | null> }) {
  const [isBusy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<Words>();
  const [reviewing, setReviewing] = createSignal<{ path: string; review: PluginInspectResult }>();
  const inspect = async (path: string) => {
    try {
      setReviewing({ path, review: reviewOf(await props.plugins.gateway.inspect(path)) });
    } catch (error: unknown) {
      setProblem(sentence("plugins-install-failed", { file: fileName(path), reason: withoutStop(pluginReason(error)) }));
    }
  };
  /** Busy from before the picker opens, so a second press while it is open opens no other. */
  const choose = async () => {
    if (isBusy()) {
      return;
    }
    setBusy(true);
    setProblem(undefined);
    try {
      await readPicked(await props.choosePackage(), inspect);
    } finally {
      setBusy(false);
    }
  };
  return (
    <div class="plugin-install">
      <Button isBusy={isBusy()} onClick={() => void choose()}>
        Install from file…
      </Button>
      <Show when={problem()}>{(text) => <InlineAlert severity="danger"><Prose text={text()} /></InlineAlert>}</Show>
      <Show when={reviewing()} keyed>
        {(shown) => <InstallReview plugins={props.plugins} path={shown.path} review={shown.review} onClose={() => setReviewing(undefined)} />}
      </Show>
    </div>
  );
}

/** A chosen package is read; one whose path isn't valid text is told in a toast and never read (#617, P-151). */
async function readPicked(picked: Picked | null, inspect: (path: string) => Promise<void>): Promise<void> {
  if (picked?.kind === "chosen") {
    await inspect(picked.path);
  } else if (picked?.kind === "not_unicode") {
    toasts.show({ message: message("plugins-package-not-unicode") });
  }
}

export function PluginList(props: PluginListProps) {
  const view = () => props.plugins.view();
  return (
    <Branch>
      <Match when={view().kind === "loading"}>
        <p class="settings-empty" aria-busy={true}>
          Loading plugins…
        </p>
      </Match>
      <Match when={view().kind === "failed" && view()}>{(failed) => <InlineAlert severity="danger">Couldn't read the plugins: {endSentence((failed() as { reason: string }).reason)}</InlineAlert>}</Match>
      <Match when={view().kind === "loaded" && view()}>
        {(loaded) => (
          <>
            <Show when={(loaded() as { canSideload: boolean }).canSideload && props.plugins.gateway.has("install")}>
              <InstallButton plugins={props.plugins} choosePackage={props.choosePackage} />
            </Show>
            <ul class="plugin-list" aria-label="Installed plugins">
              <For each={props.plugins.entries()} fallback={<li class="settings-empty">No plugins installed.</li>}>
                {(entry) => <Row plugins={props.plugins} entry={entry} toggle={props.toggle} onOpen={() => props.onOpen(entry.plugin.id)} />}
              </For>
            </ul>
          </>
        )}
      </Match>
    </Branch>
  );
}
