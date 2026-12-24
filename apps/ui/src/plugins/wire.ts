// PROVISIONAL: the `plugin.*` wire shapes of PLUGINS §7.5, typed by hand
// until the engine's methods exist. When they land, these types are replaced
// by the ones `pnpm gen:rpc` writes into `engine/rpc.gen.ts`, and the cases in
// `api/plugin-ui-cases.json` keep both sides reading the same shapes.

import type { AddEntry, FieldValue } from "../engine/rpc.gen";

/** A capability a manifest names (PLUGINS §4). */
export type CapabilityName = "network" | "sockets" | "credentials" | "storage" | "files.read" | "files.write" | "files.fs" | "exec" | "engine.jobs" | "notify";

export type Risk = "low" | "medium" | "high";

/** What a capability is limited to; only the keys its kind uses are present. */
export interface CapabilityScope {
  hosts?: string[];
  ports?: number[];
  /** `network = "*"`. */
  isAnyHost?: boolean;
  /** `local = true`. */
  isLocal?: boolean;
  /** Hosts the person entered in `url` fields, each with the field's id, and the port of a `sockets` grant. */
  fieldHosts?: { fieldId: string; host: string; port?: number }[];
  /** A `url` settings field with this grant adds the host the person enters (PLUGINS §4 "User-chosen hosts"). */
  isFromFields?: boolean;
  keys?: string[];
  purpose?: string;
  /** Bytes. */
  quota?: number;
  programs?: string[];
  /** `engine.jobs`. */
  access?: "read" | "write" | "control";
  /** `files.fs`: the folders the person chose. */
  folders?: string[];
}

export interface CapabilityView {
  name: CapabilityName;
  scope: CapabilityScope;
  risk: Risk;
  isOptional: boolean;
  /** `unavailable`: the device lacks it (PLUGINS §12). */
  state: "granted" | "revoked" | "unavailable";
}

export type PluginStatus = "enabled" | "disabled" | "updateNeedsApproval" | "faulted" | "blocklisted";

/** One `plugin.list` row. */
export interface PluginView {
  id: string;
  name: string;
  version: string;
  description: string;
  publisher?: { name: string; isVerified: boolean };
  homepage?: string;
  license?: string;
  /** The README, as text. */
  readme?: string;
  status: PluginStatus;
  /** `blocklisted`: the registry's reason. */
  blockReason?: string;
  /** Installed from a file or a URL rather than the registry. */
  isSideloaded: boolean;
  /** It declares a `ui` extension, so `plugin.ui` describes it. */
  hasUi: boolean;
  capabilities: CapabilityView[];
  /** A newer version the engine found; `newCapabilities` are those it asks for that this version doesn't, which need approval. */
  update?: { version: string; addsCapabilities: boolean; newCapabilities?: CapabilityView[] };
}

export interface PluginListResult {
  plugins: PluginView[];
  /** `plugins.allow_sideload`: whether **Install from file…** is offered. */
  canSideload: boolean;
}

/** One thing a package adds to Bitwire, as the install review lists it (PLUGINS §2). */
export interface PluginExtension {
  kind: "resolver" | "protocol" | "postProcessor" | "verifier" | "signer" | "notifier" | "events" | "scheduled" | "ui";
  name: string;
  /** `scheduled`: how often it runs, in seconds. */
  intervalSeconds?: number;
}

/** How the engine checked a package's signature (PLUGINS §9): against a verified publisher, a signature alone, or none. */
export type PackageVerification = "verified" | "signed" | "unsigned";

/**
 * `plugin.inspect`: what a package on this device would install, read and
 * checked without installing anything. `plugin` is the row `plugin.list`
 * would show, its capabilities those the manifest asks for; `packageHash`
 * is what `plugin.install` must be given, so the package installed is the
 * one reviewed.
 */
export interface PluginInspectResult {
  plugin: PluginView;
  extensions: PluginExtension[];
  verification: PackageVerification;
  /** SHA-256 of the package file, lower-case hex. */
  packageHash: string;
}

/** `plugin.ui` answers with the plugin's ui-schema v1 document, its `@` labels resolved. */
export interface PluginUiResult {
  id: string;
  /** As `ui.describe` returned it; the client validates it again (PLUGINS §7.5). */
  document: unknown;
}

export interface PluginOptionsParams {
  id: string;
  fieldId: string;
  surface: OptionSurface;
  /** The form's values now, without secrets. */
  settings: Record<string, unknown>;
  row?: OptionRow;
}

export interface WireChoice {
  value: string;
  label: string;
}

export interface PluginOptionsResult {
  choices: WireChoice[];
}

export interface PluginInvokeParams {
  id: string;
  actionId: string;
  jobIds: string[];
  /** Submitted form values, or `{}`. */
  values: Record<string, unknown>;
}

export type Tone = "info" | "success" | "warning" | "error";

/** `ui.effect` on the wire; `beginSignIn` carries the address the engine's listener made. */
export type WireEffect =
  | { kind: "showToast"; tone: Tone; message: string }
  | { kind: "copyText"; text: string }
  | { kind: "openUrl"; url: string }
  | { kind: "revealJob"; jobId: string }
  | { kind: "showForm"; form: unknown }
  | { kind: "beginSignIn"; signInId: string; url: string }
  | { kind: "refresh" };

export interface PluginInvokeResult {
  effects: unknown[];
}

export interface PluginLogEntry {
  at: number;
  level: "trace" | "debug" | "info" | "warn" | "error";
  message: string;
}

/** `plugin.logs`: the log and the Activity tab's counters. */
export interface PluginLogsResult {
  entries: PluginLogEntry[];
  calls: number;
  /** Faults in the last 10 minutes. */
  faults: number;
  peakMemoryBytes: number;
  droppedEvents: number;
  /** Scheduled tasks: name, last and next run (Unix seconds). */
  tasks: { name: string; lastRunAt?: number; nextRunAt?: number }[];
}

/** `plugin.getSettings`: values by field id; a secret is `true` when one is saved, and below `admin` scope a `url` is its origin alone (`urlOrigin`). */
export interface PluginSettingsResult {
  values: Record<string, unknown>;
  /** `url` fields whose saved value had a user name or password, which the engine took out before answering, at every scope. */
  userInfoRemoved?: string[];
}

/** `plugin.changed`: what happened to which plugin. */
export interface PluginChangedEvent {
  seq: number;
  id: string;
  change: "installed" | "uninstalled" | "enabled" | "disabled" | "updated" | "settings" | "faulted" | "signIn";
  /** `signIn`: the flow it ends, and how. */
  signIn?: { signInId: string; outcome: "done" | "failed" | "expired"; effects: unknown[] };
}

/** What a job carries for plugins once `job.get` and `job.list` report it (PLUGINS §7.5). */
export interface JobPluginFields {
  /** The plugin a `input_required` or `adapter_disabled` pause, or an `auth_required` failure, came from. */
  plugin?: { id: string; name: string };
  /** `input_required`: the form document of the plugin's `needs-input`. */
  inputForm?: unknown;
  /** Each plugin's job metadata, by plugin id. */
  pluginMeta?: Record<string, Record<string, string>>;
  /** `job.adapter` of a `when` predicate. */
  adapter?: string;
  /** `job.resources`: how many resources the job has. */
  resources?: number;
}

/** The typed data of a 1401 `plugin` or 1402 `capability_denied` refusal. */
export interface PluginErrorData {
  kind: "plugin" | "capability_denied";
  /** The plugin the refusal is about. */
  pluginId?: string;
  /** 1402: the capability it lacks. */
  capability?: CapabilityName;
}

/** When a plugin post-processor runs (PLUGINS §5.3). */
export type StepScope = "resource" | "job" | "batch";

/** A plugin post-processor in the pipeline the rules would give a row's job. */
export interface PlannedStep {
  pluginId: string;
  extension: string;
  scope: StepScope;
}

/** What a `job.probe` answer says of plugins (PLUGINS §7.5 "The add dialog"): the resolver the link would be given to first. */
export interface ProbePluginFields {
  plugin?: { id: string; extension: string };
}

/** One row of `job.planSteps`: exactly the facts `job.add` judges the rules on, as it will be sent them (ARCHITECTURE §9.2); the source is the connection's. */
export interface PlanInput {
  input: string;
  name?: string;
  suggestedName?: string;
  mime?: string;
  size?: number;
  category?: string;
}

export interface PlanStepsParams {
  /** At most `MAX_PLAN_ROWS`. */
  inputs: PlanInput[];
  options?: { queue?: string; category?: string };
}

export interface PlanStepsResult {
  /** One for each input, in order. */
  rows: { steps: PlannedStep[] }[];
}

/** A section's values by field id, as `job.add` sends them: the engine's own type. */
export type PluginValues = Record<string, FieldValue>;

/** Values by extension, `plugin:<id>/<name>`. */
export type ExtensionValues = Record<string, PluginValues>;

/** What a `job.add` entry carries for plugins: its resolver's answers, its own steps' options, and the probed facts its row was planned with, the advice its rules are judged on (FEATURES F-3.6). The engine's own fields. */
export type AddEntryPluginFields = Pick<AddEntry, "answers" | "stepOptions" | "mime" | "suggestedName" | "size">;

/** Where a plugin's option source is asked from (PLUGINS §6 `options-request`). */
export type OptionSurface = "settings" | "form" | `addDialog/${string}` | `stepOptions/${string}`;

/** The add-dialog row a source's field is about, bounded by what the extension is given anyway. */
export interface OptionRow {
  link?: string;
  name?: string;
  mime?: string;
}
