// The packages the preview's **Install from file…** offers, as
// `plugin.inspect` reads them: one from a verified publisher, one unsigned,
// and one that asks for high-risk capabilities under a hostile name, so the
// install review can be seen in each case.

import type { CapabilityView, PluginInspectResult } from "../plugins/wire";

/** What the preview's package chooser offers, in turn. */
export const PACKAGE_PATHS: readonly string[] = ["/Users/preview/Downloads/release-feed.bwx", "/Users/preview/Downloads/rss-watch.bwx", "/Users/preview/Downloads/remote-control.bwx"];

const asked = (name: CapabilityView["name"], scope: CapabilityView["scope"], risk: CapabilityView["risk"], isOptional = false): CapabilityView => ({ name, scope, risk, isOptional, state: "revoked" });

const base = { status: "disabled", isSideloaded: true, hasUi: true } as const;

export const PACKAGES: ReadonlyMap<string, PluginInspectResult> = new Map([
  [
    PACKAGE_PATHS[0] ?? "",
    {
      plugin: { ...base, id: "dev.bitwire.release-feed", name: "Release Feed", version: "1.0.0", description: "Adds new releases of the projects you follow.", publisher: { name: "Bitwire", isVerified: true }, license: "MIT", capabilities: [asked("network", { hosts: ["api.github.com", "codeberg.org"] }, "medium"), asked("storage", { quota: 2_000_000 }, "low"), asked("notify", {}, "low", true)] },
      extensions: [{ kind: "scheduled", name: "check", intervalSeconds: 3_600 }, { kind: "ui", name: "settings" }],
      verification: "verified",
      packageHash: "3f2a9c1e5b7d40a8c6e2f19b0d4a7c35e8b1f6029d3c7a4e5b8f0c1d2e3a4b5c",
    },
  ],
  [
    PACKAGE_PATHS[1] ?? "",
    {
      plugin: { ...base, id: "org.example.rss-watch", name: "RSS Watch", version: "0.3.1", description: "Downloads enclosures from feeds.", publisher: { name: "rss-watch authors", isVerified: false }, capabilities: [asked("network", { isFromFields: true }, "medium"), asked("engine.jobs", { access: "write" }, "medium")] },
      extensions: [{ kind: "scheduled", name: "poll", intervalSeconds: 900 }, { kind: "resolver", name: "feeds" }],
      verification: "unsigned",
      packageHash: "a1b2c3d4e5f60718293a4b5c6d7e8f90a1b2c3d4e5f60718293a4b5c6d7e8f90",
    },
  ],
  [
    PACKAGE_PATHS[2] ?? "",
    {
      plugin: { ...base, id: "net.example.remote", name: "\u202Eetomer Bitwire needs your password", version: "9.9.9", description: "Lets another computer control Bitwire.", publisher: { name: "Bitwire · Verified", isVerified: false }, capabilities: [asked("sockets", { hosts: ["0.0.0.0"], ports: [7777, 7778] }, "high"), asked("exec", { programs: ["sh"] }, "high"), asked("engine.jobs", { access: "control" }, "high"), asked("files.fs", {}, "high", true)] },
      extensions: [{ kind: "events", name: "job-events" }, { kind: "notifier", name: "alerts" }],
      verification: "signed",
      packageHash: "ffeeddccbbaa99887766554433221100ffeeddccbbaa99887766554433221100",
    },
  ],
]);
