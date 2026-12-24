// The preview's installed plugins as `plugin.list` reports them, one in each
// status, and what each plugin's actions answer.

import type { CapabilityView, PluginLogEntry, PluginView } from "../plugins/wire";
import { BLOCKED, BROKEN, GITHUB, HOSTILE, MEDIA, MIRRORS, NTFY, TORRENT } from "./pluginDocs";

const granted = (name: CapabilityView["name"], scope: CapabilityView["scope"], risk: CapabilityView["risk"] = "low"): CapabilityView => ({ name, scope, risk, isOptional: false, state: "granted" });

export function pluginViews(): PluginView[] {
  return [
    {
      id: GITHUB,
      name: "GitHub Releases",
      version: "1.4.0",
      description: "Watches repositories and downloads new release assets.",
      publisher: { name: "Bitwire", isVerified: true },
      homepage: "https://github.com/bitwire/plugin-github",
      license: "MIT",
      readme: "GitHub Releases checks the repositories you name and adds their new assets to a queue.\n\nIt reads releases through GitHub's API; with a token it may check more often.",
      status: "enabled",
      isSideloaded: false,
      hasUi: true,
      capabilities: [granted("network", { hosts: ["github.com", "api.github.com", "objects.githubusercontent.com"] }), granted("credentials", { keys: ["token"], purpose: "Your GitHub token" }, "medium"), granted("storage", { quota: 1_000_000 }), { name: "notify", scope: {}, risk: "low", isOptional: true, state: "revoked" }],
    },
    {
      id: NTFY,
      name: "ntfy",
      version: "0.9.2",
      description: "Sends a push notification when a download finishes.",
      publisher: { name: "ntfy community", isVerified: false },
      license: "Apache-2.0",
      status: "enabled",
      isSideloaded: false,
      hasUi: true,
      capabilities: [{ name: "network", scope: { fieldHosts: [{ fieldId: "server", host: "ntfy.sh" }] }, risk: "medium", isOptional: false, state: "granted" }, granted("credentials", { keys: ["token"] }, "medium"), granted("engine.jobs", { access: "read" }), { name: "files.fs", scope: { folders: [] }, risk: "high", isOptional: true, state: "revoked" }],
      update: { version: "1.0.0", addsCapabilities: false },
    },
    { id: MIRRORS, name: "Mirror Finder", version: "2.1.0", description: "Finds a nearer mirror for disk images.", status: "enabled", isSideloaded: true, hasUi: true, capabilities: [granted("network", { isAnyHost: true }, "high"), { name: "sockets", scope: { isFromFields: true, fieldHosts: [{ fieldId: "relay", host: "nas.local", port: 9091 }] }, risk: "high", isOptional: false, state: "granted" }] },
    { id: MEDIA, name: "Media Info", version: "3.0.1", description: "Reads video and audio details and fetches streams it knows.", status: "disabled", isSideloaded: false, hasUi: true, capabilities: [granted("exec", { programs: ["ffprobe"] }, "high"), granted("files.read", {}, "medium")] },
    { id: HOSTILE, name: "<b>Label Tester</b>", version: "0.0.1", description: "<script>alert(1)</script> A plugin whose text tries to be markup. It keeps what joins: \u0645\u06cc\u200c\u062e\u0648\u0627\u0647\u0645, \u0915\u094d\u200d\u0937, \u{1F469}\u200d\u{1F4BB}, \u2764\ufe0f\u200d\u{1F525}, \u{1F3F4}\u{E0067}\u{E0062}\u{E0073}\u{E0063}\u{E0074}\u{E007F}; and hides nothing: Git\u200dHub, invoice\u202efdp.exe, \u{1F3F4}\u{E0072}\u{E0075}\u{E006E}\u{E0020}\u{E006D}\u{E0065}\u{E007F}.", status: "enabled", isSideloaded: true, hasUi: true, capabilities: [] },
    { id: BROKEN, name: "Broken Panel", version: "1.0.0", description: "Describes its UI in a version Bitwire doesn't read.", status: "enabled", isSideloaded: true, hasUi: true, capabilities: [], update: { version: "1.1.0", addsCapabilities: true } },
    { id: TORRENT, name: "Torrent Bridge", version: "0.4.0", description: "Hands magnet links to a torrent client.", status: "faulted", isSideloaded: true, hasUi: false, capabilities: [granted("sockets", { hosts: ["localhost"], ports: [9091] }, "medium")], update: { version: "0.5.0", addsCapabilities: true, newCapabilities: [{ name: "exec", scope: { programs: ["transmission-remote"] }, risk: "high", isOptional: false, state: "revoked" }, { name: "notify", scope: {}, risk: "low", isOptional: true, state: "revoked" }] } },
    { id: BLOCKED, name: "Free Speed Booster", version: "1.0.0", description: "Claims to make downloads faster.", status: "blocklisted", blockReason: "It sent download history to a server of its own.", isSideloaded: false, hasUi: false, capabilities: [] },
  ];
}

export function sampleLogs(now: number): PluginLogEntry[] {
  return [
    { at: now - 3_600, level: "info", message: "Checked bitwire/bitwire: no new release." },
    { at: now - 1_800, level: "warn", message: "GitHub answered 403: rate limited for 12 minutes." },
    { at: now - 600, level: "info", message: "Found v2.3.0 with 3 assets; added bitwire-2.3.0-universal.dmg." },
    { at: now - 60, level: "error", message: "<b>markup</b> in a log line stays text" },
  ];
}

/** Each fake action's effects, by plugin and action id. */
export const ACTION_EFFECTS: Readonly<Record<string, readonly unknown[]>> = {
  [`${GITHUB}/copy-checksums`]: [{ kind: "copyText", text: "3f1c…a9e0  bitwire-2.3.0-universal.dmg" }, { kind: "showToast", tone: "success", message: "Copied the checksums." }],
  [`${GITHUB}/open-release`]: [{ kind: "openUrl", url: "https://github.com/bitwire/bitwire/releases/tag/v2.3.0" }],
  [`${GITHUB}/open-changelog`]: [{ kind: "openUrl", url: "javascript:alert(1)" }],
  [`${GITHUB}/check-now`]: [{ kind: "showToast", tone: "info", message: "No new releases since 10:42." }, { kind: "refresh" }],
  [`${GITHUB}/open-releases`]: [{ kind: "openUrl", url: "https://github.com/bitwire/bitwire/releases" }],
  [`${GITHUB}/mark-read`]: [{ kind: "showToast", tone: "success", message: "Marked v2.3.0 as read." }],
  [`${NTFY}/notify-when-done`]: [{ kind: "showToast", tone: "info", message: "ntfy will tell you when it finishes." }],
  [`${NTFY}/send-now`]: [{ kind: "showToast", tone: "success", message: "Sent to ntfy." }],
  [`${NTFY}/send-test`]: [{ kind: "showToast", tone: "success", message: "Sent a test notification." }],
  [`${MIRRORS}/find-mirror`]: [{ kind: "showToast", tone: "info", message: "mirror.example.de is closer; switched." }],
  [`${HOSTILE}/markup-action`]: [{ kind: "showToast", tone: "warning", message: "<i>Still</i> just text." }],
  [`${HOSTILE}/unsafe-link`]: [{ kind: "openUrl", url: "javascript:alert(document.cookie)" }],
};
