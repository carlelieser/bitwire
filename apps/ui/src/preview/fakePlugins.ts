// A plugin gateway over the preview's plugins: answers after a short delay
// as the engine would, keeps what the person changes, and says so on
// `plugin.changed`. Nothing here reaches the production build.

import type { ErrorData, JobView, ProbeResult } from "../engine/rpc.gen";
import { EngineError } from "../engine/errors";
import { probePluginFields } from "../plugins/addFields";
import { checkDescription } from "../plugins/decode";
import type { PluginGateway } from "../plugins/gateway";
import { type GrantedAddress, newPlaces, type Place } from "../plugins/grants";
import type { CapabilityName, JobPluginFields, PlanStepsParams, PluginChangedEvent, PluginInvokeParams, PluginOptionsParams, PluginView } from "../plugins/wire";
import { BROKEN, BROKEN_DOC, GITHUB, GITHUB_DOC, HOSTILE, hostileDoc, MEDIA, MIRROR_QUESTION, MIRRORS, MIRRORS_DOC, NTFY, NTFY_DOC, RELEASE_NOTES } from "./pluginDocs";
import { planRows } from "./fakeAddPlugins";
import { ACTION_EFFECTS, pluginViews, sampleLogs } from "./pluginList";
import { PACKAGES } from "./pluginPackages";
import { type ClientScope, readSettings } from "./settingsRead";

const ANSWER_MS = 250;
/** The preview plugins' secret fields. */
const SECRETS: ReadonlySet<string> = new Set(["token"]);
const SIGN_IN_MS = 3_000;
const SIGN_IN_URL = "https://github.com/login/oauth/authorize?client_id=preview";

const DOCUMENTS: Readonly<Record<string, () => unknown>> = { [GITHUB]: () => GITHUB_DOC, [NTFY]: () => NTFY_DOC, [MIRRORS]: () => MIRRORS_DOC, [MEDIA]: () => ({ version: 1 }), [HOSTILE]: hostileDoc, [BROKEN]: () => BROKEN_DOC };

/** What the preview's plugin jobs carry, by job name. */
export const PLUGIN_JOB_FIELDS: Readonly<Record<string, JobPluginFields>> = {
  "bitwire-2.3.0-universal.dmg": { pluginMeta: { [GITHUB]: { release: "v2.3.0", publishedAt: "1765000000", releaseUrl: "https://github.com/bitwire/bitwire/releases/tag/v2.3.0", assetBytes: "48213004" } } },
  "bitwire-2.3.0-x86_64.AppImage": { pluginMeta: { [GITHUB]: { release: "v2.3.0", assetBytes: "61002113" } } },
  "bitwire-2.3.0-private-symbols.zip": { plugin: { id: GITHUB, name: "GitHub Releases" }, pluginMeta: { [GITHUB]: { release: "v2.3.0" } } },
  "paused-needs-input.bin": { plugin: { id: MIRRORS, name: "Mirror Finder" }, inputForm: MIRROR_QUESTION },
  "paused-downloader-off.bin": { plugin: { id: MEDIA, name: "Media Info" }, adapter: "mediainfo" },
};

/** The preview's `url` fields with a grant: ntfy's `server` (network) and Mirror Finder's `relay` (sockets). */
function urlFields(values: Record<string, unknown>): GrantedAddress[] {
  const server = typeof values["server"] === "string" ? [{ grant: "network" as const, url: values["server"] }] : [];
  const relay = typeof values["relay"] === "string" ? [{ grant: "sockets" as const, url: values["relay"] }] : [];
  return [...server, ...relay];
}

const ASSETS_BY_PLATFORM: Readonly<Record<string, readonly string[]>> = {
  macos: ["universal.dmg", "universal.pkg"],
  windows: ["x64-setup.exe", "x64.msi", "arm64.msi"],
  linux: ["x86_64.AppImage", "amd64.deb", "x86_64.rpm"],
};

/** A release's assets for a platform, of the version the row's link names. */
function releaseAssets(platform: unknown, link: string | undefined): { value: string; label: string }[] {
  const version = /\/v(\d+\.\d+\.\d+)\//.exec(link ?? "")?.[1] ?? "2.3.0";
  const assets = typeof platform === "string" && Object.hasOwn(ASSETS_BY_PLATFORM, platform) ? ASSETS_BY_PLATFORM[platform] : [];
  return (assets ?? []).map((asset) => ({ value: `bitwire-${version}-${asset}`, label: `bitwire-${version}-${asset}` }));
}

const wait = <T>(value: () => T): Promise<T> => new Promise((resolve, reject) => setTimeout(() => {
  try {
    resolve(value());
  } catch (error: unknown) {
    reject(error);
  }
}, ANSWER_MS));

type Refusal = { kind: "plugin"; pluginId?: string } | { kind: "capability_denied"; pluginId: string; capability: CapabilityName };

const refusal = (message: string, data: Refusal) => new EngineError({ code: data.kind === "capability_denied" ? 1402 : 1401, message, data: data as unknown as ErrorData });

export class FakePlugins implements PluginGateway {
  readonly isAvailable = true;

  has(): boolean {
    return true;
  }

  private plugins: PluginView[] = pluginViews();
  /** Mirror Finder's were saved by an older version: a region it no longer offers, and a relay with a user name and password, which the engine takes out when it reads them. */
  private readonly settings: Record<string, Record<string, unknown>> = { [GITHUB]: { owner: "bitwire", token: false }, [NTFY]: { topic: "bitwire-downloads", token: true }, [MIRRORS]: { region: "af", relay: "tcp://mirror:hunter2@relay.lan:7000" } };
  private readonly listeners = new Set<(event: PluginChangedEvent) => void>();
  private seq = 0;
  private optionsAsked = 0;
  private testsSent = 0;
  private signIns = 0;

  constructor(
    private readonly canSideload = true,
    private readonly scope: ClientScope = "admin",
  ) {}

  list() {
    return wait(() => ({ plugins: structuredClone(this.plugins), canSideload: this.canSideload }));
  }

  ui(id: string) {
    return wait(() => ({ id, document: DOCUMENTS[id]?.() ?? { version: 1 } }));
  }

  /** The first question for repositories fails, as a rate-limited API would, so **Retry** can be seen; a release's assets follow the platform asked with. */
  options(params: PluginOptionsParams) {
    if (params.fieldId === "asset") {
      return wait(() => ({ choices: releaseAssets(params.settings["platform"], params.row?.link) }));
    }
    this.optionsAsked += 1;
    const owner = typeof params.settings["owner"] === "string" ? params.settings["owner"] : "bitwire";
    return wait(() => {
      if (this.optionsAsked === 1) {
        throw refusal("GitHub is rate limiting requests; try again in a minute", { kind: "plugin", pluginId: params.id });
      }
      return { choices: ["bitwire", "plugin-github", "docs", "homebrew-tap"].map((repo) => ({ value: `${owner}/${repo}`, label: `${owner}/${repo}` })) };
    });
  }

  invoke(params: PluginInvokeParams) {
    return wait(() => this.effectsOf(params));
  }

  private effectsOf(params: PluginInvokeParams): { effects: unknown[] } {
    const key = `${params.id}/${params.actionId}`;
    if (key === `${GITHUB}/release-notes`) {
      return { effects: [{ kind: "showForm", form: RELEASE_NOTES }] };
    }
    if (key === `${GITHUB}/sign-in`) {
      this.signIns += 1;
      return { effects: [{ kind: "beginSignIn", signInId: `preview-sign-in-${this.signIns}`, url: `${SIGN_IN_URL}&state=${this.signIns}` }] };
    }
    if (key === `${GITHUB}/show-latest`) {
      return { effects: [{ kind: "revealJob", jobId: "gh1" }] };
    }
    if (key === `${NTFY}/test`) {
      this.testsSent += 1;
      if (this.testsSent === 1) {
        throw refusal("The server answered 401: the access token was not accepted", { kind: "plugin", pluginId: params.id });
      }
    }
    if (key === `${NTFY}/send-now` && this.capabilityState(NTFY, "engine.jobs") !== "granted") {
      throw refusal("ntfy may not read your downloads", { kind: "capability_denied", pluginId: NTFY, capability: "engine.jobs" });
    }
    return { effects: [...(ACTION_EFFECTS[key] ?? [{ kind: "showToast", tone: "info", message: "Done." }])] };
  }

  /** The person's browser reached a sign-in: it finishes a while later, as a person signing in would; each sign-in has its own id, named by `state`. */
  browserOpened(url: string): void {
    const state = url.startsWith(`${SIGN_IN_URL}&state=`) ? url.slice(SIGN_IN_URL.length + "&state=".length) : undefined;
    if (state !== undefined) {
      setTimeout(() => this.signedIn(GITHUB, `preview-sign-in-${state}`), SIGN_IN_MS);
    }
  }

  private signedIn(id: string, signInId: string): void {
    this.settings[id] = { ...this.settings[id], token: true };
    this.emit(id, "signIn", { signInId, outcome: "done", effects: [{ kind: "showToast", tone: "success", message: "Signed in to GitHub as preview-user." }] });
  }

  /** As the engine answers a client of this fake's scope: a `url` value without user info, and below `admin` its origin alone. */
  getSettings(id: string) {
    return wait(() => readSettings(this.fieldsOf(id), this.settings[id] ?? {}, this.scope));
  }

  private fieldsOf(id: string) {
    const checked = checkDescription(DOCUMENTS[id]?.() ?? { version: 1 });
    return checked.isValid ? checked.value.settings : [];
  }

  /** A topic of `taken` is refused under its field, as the plugin's own check would. A secret is kept as saved, never as its text. */
  setSettings(id: string, values: Record<string, unknown>) {
    return wait(() => {
      if (values["topic"] === "taken") {
        throw new EngineError({ code: 1104, message: "That topic is someone else's; choose another.", data: { kind: "invalid_input", path: "values.topic" } });
      }
      const kept = Object.entries(values).map(([key, value]) => [key, SECRETS.has(key) && typeof value === "string" ? true : value] as const);
      this.settings[id] = { ...this.settings[id], ...Object.fromEntries(kept) };
      for (const place of newPlaces(urlFields(values), [])) {
        this.replaceFieldHost(id, place.grant === "sockets" ? "relay" : "server", place);
      }
      this.emit(id, "settings");
    });
  }

  enable(id: string) {
    return this.change(id, "enabled", (plugin) => ({ ...plugin, status: "enabled" }));
  }

  disable(id: string) {
    return this.change(id, "disabled", (plugin) => ({ ...plugin, status: "disabled" }));
  }

  uninstall(id: string) {
    return wait(() => {
      this.plugins = this.plugins.filter((plugin) => plugin.id !== id);
      this.emit(id, "uninstalled");
    });
  }

  grant(id: string, capability: CapabilityName) {
    return this.capability(id, capability, "granted");
  }

  revoke(id: string, capability: CapabilityName) {
    return this.capability(id, capability, "revoked");
  }

  /** Updates to the version reviewed; one no longer on offer is refused, as the engine would. */
  update(id: string, version: string) {
    const offered = this.plugins.find((plugin) => plugin.id === id)?.update?.version;
    if (offered !== version) {
      return wait(() => {
        throw refusal(`Version ${version} is no longer the update on offer; review it again`, { kind: "plugin", pluginId: id });
      });
    }
    return this.change(id, "updated", (plugin) => {
      const { update: _offer, ...rest } = plugin;
      return { ...rest, version, status: rest.status === "faulted" ? "enabled" : rest.status };
    });
  }

  /** The preview's packages read as the engine would; any other file is refused. */
  inspect(path: string) {
    return wait(() => {
      const found = PACKAGES.get(path);
      if (found === undefined) {
        throw refusal(`${path} is not a Bitwire plugin package`, { kind: "plugin" });
      }
      return structuredClone(found);
    });
  }

  /** Installs a reviewed package, off until turned on; one whose hash changed since the review is refused. */
  install(path: string, packageHash: string) {
    return wait(() => {
      const found = PACKAGES.get(path);
      if (found?.packageHash !== packageHash) {
        throw refusal("The package changed after it was reviewed; review it again", { kind: "plugin" });
      }
      this.plugins = [...this.plugins.filter((plugin) => plugin.id !== found.plugin.id), structuredClone(found.plugin)];
      this.emit(found.plugin.id, "installed");
    });
  }

  logs() {
    return wait(() => ({ entries: sampleLogs(Math.floor(Date.now() / 1000)), calls: 1_284, faults: 1, peakMemoryBytes: 14_200_000, droppedEvents: 0, tasks: [{ name: "check", lastRunAt: Math.floor(Date.now() / 1000) - 600, nextRunAt: Math.floor(Date.now() / 1000) + 3_000 }] }));
  }

  run() {
    return wait(() => undefined);
  }

  answer() {
    return wait(() => undefined);
  }

  jobFields(job: JobView): JobPluginFields {
    return PLUGIN_JOB_FIELDS[job.name] ?? {};
  }

  /** The fake engine writes them into its answer as the engine will. */
  probeFields(probe: ProbeResult) {
    return probePluginFields(probe);
  }

  /** The fake engine's rules plan the steps, as the engine's do. */
  planSteps(params: PlanStepsParams) {
    return wait(() => planRows(params));
  }

  listen(listener: (event: PluginChangedEvent) => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private capabilityState(id: string, name: CapabilityName) {
    return this.plugins.find((plugin) => plugin.id === id)?.capabilities.find((capability) => capability.name === name)?.state;
  }

  /** A `url` field with `grant` holds one place in its grant; saving another replaces it (PLUGINS §4). */
  private replaceFieldHost(id: string, fieldId: string, place: Place): void {
    const entry = { fieldId, host: place.host, ...(place.port === undefined ? {} : { port: place.port }) };
    const withHost = (capability: PluginView["capabilities"][number]) => {
      const others = (capability.scope.fieldHosts ?? []).filter((each) => each.fieldId !== fieldId);
      return capability.name === place.grant ? { ...capability, scope: { ...capability.scope, fieldHosts: [...others, entry] } } : capability;
    };
    this.plugins = this.plugins.map((plugin) => (plugin.id === id ? { ...plugin, capabilities: plugin.capabilities.map(withHost) } : plugin));
  }

  private capability(id: string, name: CapabilityName, state: "granted" | "revoked") {
    return this.change(id, "settings", (plugin) => ({ ...plugin, capabilities: plugin.capabilities.map((capability) => (capability.name === name ? { ...capability, state } : capability)) }));
  }

  private change(id: string, change: PluginChangedEvent["change"], next: (plugin: PluginView) => PluginView) {
    return wait(() => {
      this.plugins = this.plugins.map((plugin) => (plugin.id === id ? next(plugin) : plugin));
      this.emit(id, change);
    });
  }

  private emit(id: string, change: PluginChangedEvent["change"], signIn?: PluginChangedEvent["signIn"]): void {
    this.seq += 1;
    const event: PluginChangedEvent = { seq: this.seq, id, change, ...(signIn === undefined ? {} : { signIn }) };
    this.listeners.forEach((listener) => listener(event));
  }
}
