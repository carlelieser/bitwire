// The install review (FEATURES §5 "Install review"): what a package would
// install, as `plugin.inspect` read it, before anything is installed. Its
// **Install** installs that package by its hash, so a file changed since the
// review is refused (PLUGINS §7.5).

import { createSignal, For, Show } from "solid-js";

import { Button, InlineAlert, PluginText, Prose, Sheet } from "../../components";
import { message } from "../../i18n";
import { withoutStop } from "../../engine/errors";
import { sentence, type Words } from "../../i18n";
import type { Plugins } from "../context";
import { cleanPluginView, pluginReason } from "../pluginText";
import { shownText } from "../text";
import type { PluginInspectResult } from "../wire";
import { CapabilityList, HighRiskConsent, isConsented } from "./CapabilityReview";
import { PublisherLine, type Trust } from "./PublisherBadge";
import { extensionLine } from "./sentences";

/** A package's review as every part of the sheet shows it: its words cleaned once, here. */
export function reviewOf(inspected: PluginInspectResult): PluginInspectResult {
  const extensions = inspected.extensions.slice(0, 64).map((extension) => ({ ...extension, name: shownText(extension.name, "label") }));
  return { ...inspected, plugin: cleanPluginView(inspected.plugin), extensions };
}

export const fileName = (path: string) => path.split(/[\\/]/).at(-1) ?? path;

export interface InstallReviewProps {
  plugins: Plugins;
  path: string;
  review: PluginInspectResult;
  onClose: () => void;
}

/** The badge and the alert both read the engine's check of the package, never the publisher's own claim. */
const reviewTrust = (review: PluginInspectResult): Trust => (review.verification === "verified" ? "verified" : "unverified");

function About(props: { review: PluginInspectResult }) {
  const plugin = () => props.review.plugin;
  const trust = () => reviewTrust(props.review);
  return (
    <>
      <p class="plugin-list-meta">
        {plugin().version}
        {plugin().publisher === undefined ? "" : " · "}
        <PublisherLine publisher={plugin().publisher?.name} trust={trust()} />
      </p>
      <Show when={trust() !== "verified"}>
        <InlineAlert severity="warning">{message("plugins-unverified")}</InlineAlert>
      </Show>
      <p class="plugin-message">
        <PluginText text={plugin().description} />
      </p>
    </>
  );
}

function Adds(props: { review: PluginInspectResult }) {
  return (
    <Show when={props.review.extensions.length > 0}>
      <ul class="plugin-review-list" aria-label={message("plugins-what-it-adds-label")}>
        <For each={props.review.extensions}>{(extension) => <li class="plugin-review-row"><Prose text={extensionLine(extension)} /></li>}</For>
      </ul>
    </Show>
  );
}

export function InstallReview(props: InstallReviewProps) {
  const [isUnderstood, setUnderstood] = createSignal(false);
  const [isBusy, setBusy] = createSignal(false);
  const [problem, setProblem] = createSignal<Words>();
  const name = () => props.review.plugin.name;
  const capabilities = () => props.review.plugin.capabilities;
  const install = () => {
    setBusy(true);
    setProblem(undefined);
    props.plugins.gateway.install(props.path, props.review.packageHash).then(
      () => props.onClose(),
      (error: unknown) => (setBusy(false), setProblem(sentence("plugins-install-failed", { file: fileName(props.path), reason: withoutStop(pluginReason(error)) }))),
    );
  };
  const footer = (
    <>
      <Button onClick={() => props.onClose()}>{message("add-cancel")}</Button>
      <Button variant="primary" isBusy={isBusy()} disabled={!isConsented(capabilities(), isUnderstood())} onClick={install}>
        {message("plugins-install-button")}
      </Button>
    </>
  );
  return (
    <Sheet title={sentence("plugins-install-title", { plugin: name() })} fromPlugin={name()} isOpen={true} onClose={() => props.onClose()} footer={footer}>
      <div class="plugin-sheet-body">
        <About review={props.review} />
        <CapabilityList label={message("plugins-permissions-asks-for")} capabilities={capabilities()} />
        <Adds review={props.review} />
        <HighRiskConsent pluginName={name()} capabilities={capabilities()} isUnderstood={isUnderstood()} onChange={setUnderstood} />
        <Show when={problem()}>{(text) => <InlineAlert severity="danger"><Prose text={text()} /></InlineAlert>}</Show>
      </div>
    </Sheet>
  );
}
