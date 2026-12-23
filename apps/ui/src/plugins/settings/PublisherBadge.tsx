// Who made a plugin, and what Bitwire can say of it (FEATURES §5 "Plugins"):
// the publisher's name as the plugin list gives it, then a badge the app
// draws, which no plugin text can imitate: "Verified" when the engine
// checked the package's signature against a verified publisher (PLUGINS
// §9.1), "Unverified" for any other sideloaded plugin (§9.2).

import { BadgeCheck, ShieldAlert } from "lucide-solid";
import { Show } from "solid-js";

import type { PluginView } from "../wire";

export function VerifiedBadge() {
  return (
    <span class="plugin-badge plugin-badge-verified">
      <BadgeCheck size={12} aria-hidden={true} />
      Verified
    </span>
  );
}

export function UnverifiedBadge() {
  return (
    <span class="plugin-badge plugin-badge-unverified">
      <ShieldAlert size={12} aria-hidden={true} />
      Unverified
    </span>
  );
}

/** The publisher's name, if any, then the app's badge: Verified as the engine checked it, else Unverified for a sideload. */
export function PublisherLine(props: { plugin: Pick<PluginView, "publisher" | "isSideloaded"> }) {
  const isVerified = () => props.plugin.publisher?.isVerified === true;
  return (
    <>
      <Show when={props.plugin.publisher}>{(publisher) => <span class="plugin-publisher">{publisher().name}</span>}</Show>
      <Show when={isVerified()}>
        <VerifiedBadge />
      </Show>
      <Show when={props.plugin.isSideloaded && !isVerified()}>
        <UnverifiedBadge />
      </Show>
    </>
  );
}
