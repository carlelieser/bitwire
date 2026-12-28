// Who made a plugin, and what Bitwire can say of it (FEATURES §5 "Plugins"):
// the publisher's name as the plugin list gives it, then a badge the app
// draws, which no plugin text can imitate: "Verified" when the engine
// checked the package's signature against a verified publisher (PLUGINS
// §9.1), "Unverified" for any other sideloaded plugin (§9.2).

import { BadgeCheck, ShieldAlert } from "lucide-solid";
import { Show } from "solid-js";

import { PluginText } from "../../components";
import { message } from "../../i18n";
import type { PluginView } from "../wire";

export function VerifiedBadge() {
  return (
    <span class="plugin-badge plugin-badge-verified">
      <BadgeCheck size={12} aria-hidden={true} />
      {message("plugins-verified")}
    </span>
  );
}

export function UnverifiedBadge() {
  return (
    <span class="plugin-badge plugin-badge-unverified">
      <ShieldAlert size={12} aria-hidden={true} />
      {message("plugins-unverified-badge")}
    </span>
  );
}

/** What Bitwire can say of who made a plugin: `unstated` for one from the registry whose publisher is not verified. */
export type Trust = "verified" | "unverified" | "unstated";

/** An installed plugin's trust: Verified as the engine checked it, else Unverified for a sideload. */
export const trustOf = (plugin: Pick<PluginView, "publisher" | "isSideloaded">): Trust => {
  if (plugin.publisher?.isVerified === true) {
    return "verified";
  }
  return plugin.isSideloaded ? "unverified" : "unstated";
};

export function PublisherLine(props: { publisher: string | undefined; trust: Trust }) {
  return (
    <>
      <Show when={props.publisher}>{(publisher) => <span class="plugin-publisher"><PluginText text={publisher()} /></span>}</Show>
      <Show when={props.trust === "verified"}>
        <VerifiedBadge />
      </Show>
      <Show when={props.trust === "unverified"}>
        <UnverifiedBadge />
      </Show>
    </>
  );
}
