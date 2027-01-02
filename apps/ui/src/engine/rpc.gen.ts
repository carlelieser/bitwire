// Generated from api/bitwire-rpc.json by `pnpm gen:rpc`; do not edit.

export interface RpcCaller {
  call(method: string, params?: unknown): Promise<unknown>;
}

/**
 * An input with the options only its own job takes.
 */
export interface AddEntry {
  /**
   * The add dialog's answers for the resolver `job.probe` named, keyed
   * `plugin:<id>/<name>` (PLUGINS §7.5). Stored sealed; only that
   * resolver reads them, and answers for another reach no plugin.
   */
  answers?: Record<string, Record<string, FieldValue>>;
  /**
   * Its category's id, in place of the shared one.
   */
  category?: string;
  /**
   * `algorithm:hex`, or bare hex named by its length: 32 digits MD5, 40
   * SHA-1, 64 SHA-256, 128 SHA-512. BLAKE3 needs its prefix.
   */
  checksum?: string;
  input: string;
  /**
   * 128 random bits as 32 hex digits, new for each row. A job that holds
   * it answers the row as the same add, when the row is the one that
   * added it, and refuses it with `data.field: "key"` when it is not.
   * Free again once its job is forgotten.
   */
  key?: string;
  /**
   * The media type its probe found: advice the rules are judged on
   * (FEATURES F-3.6 "Facts at the add").
   */
  mime?: string;
  /**
   * The file's name, instead of the one the server suggests.
   */
  name?: string;
  /**
   * Request options and connection limit for this job alone, each in
   * place of the shared one of the same name.
   */
  options?: OptionsChange;
  /**
   * A checksum `job.probe` found published next to the URL, written as
   * `checksum` is; kept with the sidecar file as its origin.
   */
  publishedChecksum?: string;
  /**
   * The size its probe found, in bytes, as advice like `mime`. Anything
   * but an unsigned integer is refused with `data.path` at it.
   */
  size?: number;
  /**
   * Options for its `resource` and `job` steps, by step, laid over the
   * options its rule's step carries. Stored sealed.
   */
  stepOptions?: Record<string, Record<string, FieldValue>>;
  /**
   * The name its probe found, as advice like `mime`.
   */
  suggestedName?: string;
}

/**
 * One input of `job.add`: the input alone, or with options of its own.
 * An entry is read field by field, so a refusal names the path inside it.
 */
export type AddInput = string | AddEntry;

/**
 * Options shared by every input of one `job.add`. The request options are
 * stored encrypted; no result reports a header or cookie value. Cookies
 * and headers go only to each input's own origin (scheme, host, and port).
 */
export interface AddOptions {
  /**
   * A category's id, set by hand, so the name and media type no longer
   * change it; absent takes the one they give.
   */
  category?: string;
  /**
   * What each job does when a file already has its name, in place of
   * `storage.conflict`; `overwrite` needs the entry's own `name`.
   */
  conflict?: ConflictPolicy;
  /**
   * The `Cookie` header's value, such as `session=abc; theme=dark`.
   */
  cookies?: Secret;
  /**
   * How each job signs in when its server asks; only when every input
   * that takes them shares one origin.
   */
  credentials?: CredentialsParams;
  /**
   * Absolute folder for the files; defaults to the queue's, then the
   * category's while `storage.sort_by_category` is on, then
   * `storage.default_dir`.
   */
  directory?: string;
  /**
   * Bytes per second each job downloads at most, 1,000 to
   * 100,000,000,000, under its queue's and the engine's limits.
   */
  downloadLimit?: number;
  /**
   * Extra request headers, in order; a name may repeat.
   */
  headers?: RequestHeader[];
  /**
   * Concurrent range requests for each job, 1 to 32, in place of
   * `connections.per_job`; the per-host and total caps still apply.
   */
  maxConnections?: number;
  /**
   * Each job is a private download (FEATURES F-7.3); `false` when absent.
   */
  private?: boolean;
  /**
   * Queue id; defaults to the default queue.
   */
  queue?: string;
  /**
   * An `http` or `https` URL sent as `Referer`, without its fragment.
   * It can name a private page, so it is a secret like the cookies.
   */
  referrer?: Secret;
  /**
   * How every job of the call begins; `queued` when absent.
   */
  start?: AddStart;
  /**
   * Options for the call's `batch` steps, by step (PLUGINS §5.3): one
   * set for the batch, kept sealed by every job of the call.
   */
  stepOptions?: Record<string, Record<string, FieldValue>>;
  /**
   * Replaces Bitwire's own `User-Agent`.
   */
  userAgent?: string;
}

/**
 * `job.add`'s result. Its size does not grow with the jobs past the
 * views it lists: about 30 bytes an added or skipped job, for `ids` and
 * `skippedIds`.
 */
export interface AddResult {
  /**
   * How many jobs were added.
   */
  addedCount?: number;
  /**
   * The id of every added job, in the order of `inputs`.
   */
  ids?: string[];
  /**
   * The first added jobs, in the order of `inputs`, as every result
   * lists ([`listing`](super::listing)): at most 1,000, and fewer when
   * their views would pass 4 MiB.
   */
  jobs: JobView[];
  /**
   * The inputs that added no job, each with why. Absent when none.
   */
  notAdded?: NotAdded[];
  /**
   * The rows left out as a repeat of an earlier row of the same call,
   * each with that row's index, sorted by `index`, under every
   * `onDuplicate` rule. A row that repeats an existing job instead
   * follows the rule, as `skipped` or a new job. Absent when none.
   */
  repeats?: Repeat[];
  /**
   * The indices in `inputs` of the inputs left out as duplicates that
   * carried request options, shared or their own, which no job took:
   * the existing job keeps its own. Absent when none.
   */
  requestOptionsNotApplied?: number[];
  /**
   * The inputs whose key a job already held for the same row, each with
   * that job's id: the same add, sent again, which added nothing. Absent
   * when none.
   */
  sameAdd?: SameAdd[];
  /**
   * The first existing jobs `onDuplicate: "skip"` left in place, listed
   * as `jobs` is.
   */
  skipped?: JobView[];
  /**
   * How many existing jobs `onDuplicate: "skip"` left in place.
   */
  skippedCount?: number;
  /**
   * The id of every existing job `onDuplicate: "skip"` left in place,
   * in the order of `inputs`, even past the list cap on `skipped`.
   * Absent when none.
   */
  skippedIds?: string[];
}

/**
 * How the jobs of one `job.add` begin (ARCHITECTURE §9.2). The jobs are
 * stored in this state in the add's own write, so a job added paused never
 * starts, however soon its queue has a slot. From v0.2, **Start at…**
 * adds a value here, `{ "at": seconds }`, by the same seam.
 */
export type AddStart = "queued" | "paused";

/**
 * The values a setting takes: its choices, or its kind with its range.
 */
export type AllowedValues = {
  name: "oneOf";
  values: string[];
} | {
  max: number;
  min: number;
  name: "wholeNumber";
} | {
  max: number;
  min: number;
  name: "size";
} | {
  max: number;
  min: number;
  name: "duration";
};

/**
 * How a server asked for a sign-in, for a client to ask the person.
 */
export interface AuthChallenge {
  /**
   * The origin that asked (`https://files.example.com`), which may be a
   * redirect's rather than the link's own.
   */
  origin: string;
  /**
   * The server's name for what it protects: its own text, to show as it
   * is and never to act on. Cleaned by the rule for untrusted text
   * (ARCHITECTURE §12.3) and cut to [`AuthChallenge::MAX_REALM_CHARS`]
   * characters ([`AuthChallenge::shown_realm`]); absent when it gave none.
   */
  realm?: string;
  /**
   * The schemes the server offered that Bitwire answers, in the
   * server's order and without repeats; empty when it offered none of them.
   */
  schemes: AuthScheme[];
}

/**
 * A way of signing in to a server that Bitwire can answer (RFC 9110 §11).
 */
export type AuthScheme = "basic" | "digest" | "bearer";

/**
 * A browser whose extension has connected to this engine.
 */
export interface BrowserConnectionView {
  /**
   * One of the engine's browser names, `other` for one it does not name.
   */
  browser: string;
  extensionId: string;
  /**
   * Unix seconds of the last connection.
   */
  lastAt: number;
}

/**
 * A capability by the name the manifest uses (PLUGINS §4).
 */
export type CapabilityName = "network" | "sockets" | "credentials" | "storage" | "files.read" | "files.write" | "files.fs" | "exec" | "engine.jobs" | "notify";

/**
 * What a capability is limited to; only the keys its kind uses are present.
 */
export interface CapabilityScope {
  access?: EngineAccessLevel;
  hosts?: string[];
  /**
   * `hosts = "*"`.
   */
  isAnyHost?: boolean;
  /**
   * `local = true`.
   */
  isLocal?: boolean;
  keys?: string[];
  ports?: number[];
  programs?: string[];
  purpose?: string;
  /**
   * Bytes.
   */
  quota?: number;
}

/**
 * Whether the plugin may use a capability it asks for.
 */
export type CapabilityState = "granted" | "revoked" | "unavailable";

export interface CapabilityView {
  isOptional: boolean;
  name: CapabilityName;
  risk: RiskLevel;
  scope: CapabilityScope;
  state: CapabilityState;
}

/**
 * When the add dialog shows for a captured download (FEATURES F-1.4).
 */
export type CaptureDialog = "always" | "never" | "when_needed";

/**
 * `capture.getSettings`'s result.
 */
export interface CaptureSettings {
  dialog: CaptureDialog;
  /**
   * The auto-capture size threshold, as `settings.get` shows it.
   */
  minSize: string;
  siteRules: SiteRuleView[];
}

/**
 * One category: a built-in one, by its fixed id, or one a person made.
 */
export interface CategorySetting {
  /**
   * Extensions without the dot, matched in any case; at most 64.
   */
  extensions?: string[];
  /**
   * Absolute; absent puts its jobs in a folder of its name inside
   * `storage.default_dir`.
   */
  folder?: string;
  /**
   * Built in: `documents`, `archives`, `audio`, `video`, `images`,
   * `programs`, `disk_images`, `other`. Made by a person: 1 to 64
   * lowercase letters, digits, and `-`, starting with a letter or digit.
   */
  id: string;
  /**
   * 1 to 64 characters that are a folder's name as they are, unlike
   * any other category's name in NFC and ignoring case.
   */
  name: string;
}

/**
 * A setting that differs from its default, shown as its kind allows
 * (FEATURES F-7.3). A secret is never listed.
 */
export type ChangedSetting = {
  key: string;
  shown: "value";
  value: ShownValue;
} | {
  count: number;
  key: string;
  shown: "count";
} | {
  key: string;
  shown: "changed";
};

/**
 * `job.checkDuplicates`'s result.
 */
export interface CheckDuplicatesResult {
  /**
   * One answer for each of `inputs`, in order.
   */
  duplicates: DuplicateRow[];
}

/**
 * Where a checksum came from.
 */
export type ChecksumOriginView = "metalink" | "plugin" | "user" | "header" | "sidecar";

/**
 * What verifying against a checksum found.
 */
export type ChecksumStatus = "verified" | "unverified" | "mismatch" | "unsupported" | "ignored";

export interface ChecksumView {
  /**
   * Hexadecimal digest the file had when last hashed; set once hashed.
   */
  actual?: string;
  /**
   * Lowercase: `md5`, `sha1`, `sha256`, `sha512`, `blake3`, or a
   * verifier plugin's name, which keeps its dashes (`xxh-128`).
   */
  algorithm: string;
  /**
   * Hexadecimal.
   */
  expected: string;
  /**
   * MD5 and SHA-1, which no longer resist deliberate tampering.
   */
  isWeak: boolean;
  origin: ChecksumOriginView;
  /**
   * `[start, end)` of the bytes a piece checksum covers, such as the
   * `Content-Digest` of one response; absent for the whole file.
   */
  range?: number[];
  status: ChecksumStatus;
  /**
   * Unix seconds the file was found to match.
   */
  verifiedAt?: number;
}

/**
 * Ignores fields it does not know, so a client of any version reaches negotiation.
 */
export interface ClientInfo {
  name: string;
  version: string;
}

/**
 * What a job does when a file already has its name (`storage.conflict`,
 * FEATURES F-4.2). Two jobs never share a name under any policy.
 */
export type ConflictPolicy = "rename" | "overwrite" | "skip" | "fail";

/**
 * A connection limit (FEATURES F-2.1): the host's, or the global one.
 */
export type ConnectionLimit = "host" | "global";

/**
 * Where a connection is in its life.
 */
export type ConnectionStatus = "downloading" | "connecting" | "stalled" | "retrying";

/**
 * One connection, open or waiting to retry.
 */
export interface ConnectionView {
  bytesPerSecond: number;
  /**
   * The host it fetches from, with the port when not the scheme's default.
   */
  host?: string;
  /**
   * It races another connection over the same range.
   */
  isRacer: boolean;
  /**
   * `[start, end)` of the bytes it has still to fetch.
   */
  remaining: number[];
  /**
   * How often its range was retried after a failure, since it last made
   * progress.
   */
  retries: number;
  status: ConnectionStatus;
}

/**
 * The job's cookies, without their values.
 */
export interface CookiesView {
  /**
   * How many `name=value` pairs the `Cookie` value holds.
   */
  count: number;
  /**
   * The pairs' names, in order; a pair without a name is counted only.
   */
  names: string[];
}

export interface CountExpiredResult {
  /**
   * The finished downloads the value would remove from the history now.
   */
  count: number;
  /**
   * While the engine watches a wall clock reading it does not believe
   * yet (FEATURES F-3.4): what the value would remove once it does.
   */
  pending?: PendingExpiry;
}

/**
 * The counts a policy of a unit may keep, from `min` to `max`.
 */
export interface CountRange {
  max: number;
  min: number;
  unit: RetentionUnit;
}

/**
 * `job.counts`'s result: the numbers the sidebar shows, whatever the list
 * is searching or filtering, read together so they agree.
 */
export interface CountsResult {
  /**
   * Every job, history included.
   */
  all: number;
  /**
   * The jobs in each category that has one, by category id; a job whose
   * category was removed counts under its old id.
   */
  categories: GroupCount[];
  /**
   * The jobs in each queue that has one, by queue id.
   */
  queues: GroupCount[];
  /**
   * The jobs in each state that has one, in a job's life order. A job
   * is in exactly one.
   */
  states: StateCount[];
}

/**
 * How to sign in, sent only once the server asks and only to the input's
 * own origin. To an `http` input only with `allowUnencrypted`, as anyone
 * on the way could read them.
 */
export type CredentialsParams = {
  allowUnencrypted?: boolean;
  password: Secret;
  scheme: "password";
  /**
   * Printable ASCII without a colon.
   */
  userName: Secret;
} | {
  allowUnencrypted?: boolean;
  scheme: "bearer";
  /**
   * `token68`: letters, digits, and `-._~+/`, then any `=` signs.
   */
  token: Secret;
};

/**
 * What a job's credentials are, as `scheme` names them in `credentials`.
 */
export type CredentialsScheme = "password" | "bearer";

/**
 * That the job has credentials, and of what kind, without them.
 */
export interface CredentialsView {
  /**
   * Whether they may go to an `http` origin.
   */
  allowUnencrypted: boolean;
  scheme: CredentialsScheme;
}

/**
 * The names of the texts cut to their bound, each once: the `cut` member
 * of a job's view, of a probe's reply, and of a job's stored options. A
 * name this version does not know is left out as it is read, as the text
 * it named is one this version never shows.
 */
export type CutTexts = JobText[];

export interface DiagnosticsCounts {
  /**
   * The jobs in each state that has one, in a job's life order; every
   * job is counted, and none is named.
   */
  byState: StateCount[];
  /**
   * The built-in categories and the person's.
   */
  categories: number;
  queues: number;
}

/**
 * `engine.diagnostics`'s result. Its order follows the engine's state
 * alone, so the same state gives the same bytes.
 */
export interface DiagnosticsResult {
  /**
   * The settings whose value in effect differs from their default, in
   * the order `settings.get` lists them.
   */
  changedSettings: ChangedSetting[];
  counts: DiagnosticsCounts;
  engine: EngineFacts;
  /**
   * Every installed plugin, by id.
   */
  plugins: PluginFacts[];
  /**
   * The engine's latest warnings, oldest first, each cut to 512 bytes:
   * a host written `[host]`, the home folder `~`.
   */
  warnings: string[];
  /**
   * How many warnings since the engine started are older than those.
   */
  warningsDropped: number;
}

/**
 * The volume a `disk_full` pause found full.
 */
export interface DiskFullView {
  /**
   * The disk that ran out is the one under Bitwire's own data, not the
   * download's.
   */
  dataFolder?: boolean;
  /**
   * Bytes the download needs beyond what the volume had free; absent
   * when the size is unknown or the volume had room again, and always
   * when `dataFolder` is set.
   */
  neededBytes?: number;
  /**
   * The volume's label, else its mount point or drive; absent only when
   * `dataFolder` is set and its volume could not be read.
   */
  volume?: string;
}

/**
 * What `job.add` with `onDuplicate` `skip`, `replace`, or `error` makes of
 * one row. With `add` a row a job has is added, and a repeat is still left out.
 */
export type DuplicateRow = {
  kind: "fresh";
} | {
  job: string;
  kind: "existing";
  state: JobState;
} | {
  kind: "repeat";
  of: number;
} | {
  error: RpcError;
  kind: "invalid";
};

/**
 * Where `job.move` puts jobs among the others.
 */
export type Edge = "top" | "bottom";

/**
 * How far `engine.jobs` reaches.
 */
export type EngineAccessLevel = "read" | "write" | "control";

export interface EngineFacts {
  /**
   * The schema of the engine's database.
   */
  schemaVersion: number;
  /**
   * Whole seconds since the engine started.
   */
  uptimeSeconds: number;
  version: string;
}

/**
 * The engine's limits in effect: what `engine.setLimits` answers.
 */
export interface EngineLimits {
  /**
   * Bytes per second; absent is unlimited.
   */
  download?: number;
}

/**
 * `engine.status`.
 */
export interface EngineStatus {
  /**
   * Clients connected to the endpoint, one per connection.
   */
  clients: number;
  /**
   * A job was ever added, even if none is left: tells a first run from
   * a cleared history.
   */
  hasHadJobs: boolean;
  pausedJobs: number;
  queuedJobs: number;
  /**
   * Jobs holding a queue slot: starting, active, waiting, and finishing.
   */
  runningJobs: number;
  /**
   * Seconds the engine has been up, read from its own clock.
   */
  uptimeSeconds: number;
  version: string;
}

/**
 * Why a probe failed, as a failed job would say it.
 */
export interface ErrorCause {
  /**
   * How the server asked for a sign-in, for `auth_required`.
   */
  challenge?: AuthChallenge;
  /**
   * What went wrong beyond the kind, when the adapter could tell.
   */
  detail?: FailureDetail;
  /**
   * The kind a failed job would report (ARCHITECTURE §9.3).
   */
  kind: JobErrorKind;
  /**
   * The HTTP status the server answered with.
   */
  status?: number;
}

/**
 * What an RPC error's `data` carries (ARCHITECTURE §9.3), so a client can
 * tell refusals apart without reading the message.
 */
export interface ErrorData {
  /**
   * `invalid_input` of a setting other than a speed limit or a
   * category: what the setting `data.path` names allows.
   */
  allowed?: AllowedValues;
  /**
   * `capability_denied`: the capability, by its manifest name.
   */
  capability?: CapabilityName;
  /**
   * `invalid_input`: which refusal it is, where the code alone does not
   * say; front ends match it and word it themselves.
   */
  detail?: RefusalDetail;
  /**
   * A probe that reached the source and failed.
   */
  error?: ErrorCause;
  /**
   * `invalid_input` and `invalid_params`: the parameter that was refused.
   */
  field?: ErrorField;
  /**
   * `invalid_input` with `detail` `torrents_unavailable`: the index of
   * every magnet or `.torrent` input in the call, rising.
   */
  inputs?: number[];
  /**
   * `duplicate`: the job that already has the input.
   */
  jobId?: string;
  /**
   * Repeats the code's name.
   */
  kind: ErrorKind;
  /**
   * `connections_in_use`: the connection limit still full.
   */
  limit?: ConnectionLimit;
  /**
   * `invalid_input`: the setting a layer above the stored ones fixes.
   */
  locked?: SettingLocked;
  /**
   * `too_large`: the frame limit in bytes, which the reply would pass.
   */
  max?: number;
  /**
   * `invalid_params`: the most rows one `job.add`, `job.previewNames`,
   * or `job.checkDuplicates` takes, when `inputs` held more.
   */
  maxRows?: number;
  /**
   * `invalid_input` of a write that leaves two settings checked
   * together disagreeing: the other one, and where its value comes from.
   */
  pair?: PairRefusal;
  /**
   * `invalid_input` with a request option's or a category's `field`, a
   * job's `downloadLimit`, or `data.allowed`, and `invalid_params` with
   * `field` `key`: where in the params the refused value is, such as
   * `inputs[1].options.headers[0].value`, `categories.user[2].name`,
   * `inputs[3].key`, or a setting's key; never the value.
   */
  path?: string;
  /**
   * `plugin`, `capability_denied`, `not_found`, and `duplicate` of a
   * `plugin.*` call: the plugin it concerns.
   */
  pluginId?: string;
  /**
   * `invalid_params`: the limit a refused `job.list` query went past.
   */
  queryLimit?: QueryLimit;
  /**
   * `internal`: what went wrong, when a client can act on it.
   */
  reason?: InternalReason;
  /**
   * `host_busy`: when the host's quiet period ends, in Unix seconds.
   */
  retryAt?: number;
  /**
   * `invalid_input`: the rule the refused speed limit,
   * `history.retention`, or folder broke.
   */
  rule?: RefusedRule;
  /**
   * `invalid_input` of a link or folder longer than a job's may be
   * (ARCHITECTURE §9.2), and `internal` of a reply too large for a
   * message: how long it was, and the most it may be.
   */
  size?: SizeExceeded;
  /**
   * `storage`: what went wrong on disk.
   */
  storage?: StorageErrorKind;
  /**
   * `invalid_input`: a file of this name is already in the folder.
   */
  takenName?: string;
  /**
   * `storage` `no_space` from Bitwire's own database: the volume of its
   * data folder, as `DiskFullView.volume` names one; absent when the
   * engine could not tell.
   */
  volume?: string;
}

/**
 * The parameter a refusal is about (`data.field`), by the name the caller
 * gave it. Each value is named on its own, so fields of other methods and
 * settings join the list as they are, whatever their spelling.
 */
export type ErrorField = "download" | "downloadLimit" | "limits.download" | "limits.presets" | "history.retention" | "headers" | "cookies" | "userAgent" | "referrer" | "maxConnections" | "conflict" | "credentials" | "answers" | "query" | "category" | "categories.builtin" | "categories.user" | "cursor" | "ids" | "idPrefix" | "input" | "key" | "directory" | "storage.default_dir" | "host" | "proxy.manual.host" | "proxy.manual.port" | "proxy.manual.user" | "password";

/**
 * Error codes (ARCHITECTURE §9.3): JSON-RPC's reserved codes plus
 * Bitwire's stable ones; `data.kind` repeats [`ErrorKind::name`].
 */
export type ErrorKind = "parse_error" | "invalid_request" | "method_not_found" | "invalid_params" | "internal" | "unauthorized" | "forbidden" | "version_unsupported" | "not_found" | "invalid_state" | "duplicate" | "invalid_input" | "too_large" | "unsupported_locator" | "storage" | "plugin" | "capability_denied" | "busy" | "superseded" | "connections_in_use" | "host_busy";

export type ExtensionKindName = "resolver" | "protocol" | "signer" | "verifier" | "postProcessor" | "notifier" | "events" | "scheduled" | "ui";

/**
 * One extension a package declares.
 */
export interface ExtensionView {
  /**
   * `scheduled`: how often it runs.
   */
  intervalSeconds?: number;
  kind: ExtensionKindName;
  name: string;
}

/**
 * What went wrong, beyond the kind, for a client to word the failure
 * itself (FEATURES §5 "Engine errors").
 */
export type FailureDetail = "unresolved_host" | "untrusted_certificate" | "revoked_certificate" | "revocation_unknown" | "credentials_unavailable" | "credentials_unreadable" | "conflict_skip" | "conflict_fail" | "folder_in_the_way" | "file_in_the_way" | "names_exhausted" | "sign_in_needed" | "sign_in_not_sent" | "sign_in_rejected" | "proxy_sign_in_needed" | "proxy_unreachable" | "proxy_not_set" | "proxy_refused" | "proxy" | "network_path";

/**
 * A field's value, as the add dialog sends it: `string`, `text`, `url`,
 * and `select` a string, `number` a number, `bool` a boolean, `list` and
 * `multiselect` a list of strings, `map` an object of strings.
 */
export type FieldValue = string | number | boolean | string[] | Record<string, string>;

/**
 * The job stayed in its folder: `category`'s folder, which is not kept,
 * was the one too long.
 */
export interface FolderKept {
  /**
   * The id of the category whose folder it was.
   */
  category: string;
  reason: FolderKeptReason;
}

/**
 * Why category sorting left a job in the folder it has.
 */
export type FolderKeptReason = "tooLong";

/**
 * The rule a refused folder broke, told apart by its `name`. A folder
 * that is too long is `data.size`, not a rule.
 */
export type FolderRule = {
  name: "notAbsolute";
} | {
  name: "notFound";
} | {
  name: "notADirectory";
} | {
  name: "notWritable";
};

/**
 * The room on the folder's volume; `freeBytes` is `null`, with no volume,
 * when `reason` says why it was not measured.
 */
export interface FreeSpaceResult {
  /**
   * Always sent: `null` when the folder was not measured.
   */
  freeBytes: number | null;
  reason?: Unmeasured;
  /**
   * The volume's label, else its mount point or drive.
   */
  volume?: string;
}

export interface GroupCount {
  count: number;
  id: string;
}

/**
 * `api.hello` result.
 */
export interface HelloResult {
  /**
   * The engine's own version.
   */
  engine: string;
  /**
   * The sorted names of every method the engine serves on this
   * connection's scope, taken from the router's own table; at most 256.
   */
  methods: string[];
  scope: Scope;
  /**
   * The selected API version.
   */
  version: number;
}

/**
 * Why a layer's entry is not in effect although the policy is.
 */
export type IgnoredReason = "no_such_setting" | "conflicts_with_policy";

/**
 * An entry of a layer that is left out of what is in effect.
 */
export interface IgnoredSetting {
  key: string;
  /**
   * The layer that holds the entry.
   */
  layer: SettingLayer;
  reason: IgnoredReason;
}

export type Include = "segments" | "connections" | "request" | "log";

/**
 * The job's stored link, exactly as it was given.
 */
export interface InputResult {
  input: string;
}

/**
 * Why a call failed as `internal`, when a client can do better than say so.
 */
export type InternalReason = "reply_too_large";

/**
 * Stable kinds a failed job reports in `error.kind` (ARCHITECTURE §9.3).
 */
export type JobErrorKind = "network" | "http_status" | "tls" | "auth_required" | "link_expired" | "remote_changed" | "no_source" | "checksum_mismatch" | "storage" | "signature_invalid" | "post_process" | "archive_password" | "archive_incomplete" | "scan_rejected" | "plugin_fault" | "host_key_unknown" | "file_exists" | "internal";

export interface JobErrorView {
  /**
   * How the server asked for a sign-in, for `auth_required`.
   */
  challenge?: AuthChallenge;
  /**
   * What went wrong beyond the kind, when the engine could tell.
   */
  detail?: FailureDetail;
  /**
   * The final HTTP response's status, when the failure came from one;
   * absent for network, TLS, disk and other non-HTTP failures.
   */
  httpStatus?: number;
  /**
   * A job error kind such as `network` or `link_expired` (ARCHITECTURE §9.3).
   */
  kind: string;
  /**
   * What the engine said about it; absent when it gave no message.
   */
  message?: string;
}

/**
 * `job.added`.
 */
export interface JobEvent {
  job: JobView;
  seq: number;
}

/**
 * Jobs that match every field given; at least one is needed.
 */
export interface JobFilter {
  /**
   * Category id.
   */
  category?: string;
  /**
   * Queue id.
   */
  queue?: string;
  state?: JobState;
}

export interface JobLogView {
  /**
   * Oldest first.
   */
  entries: LogEntryView[];
  /**
   * Older entries were dropped to keep the log within its bounds, or
   * left out to keep this view within [`MAX_LOG_BYTES`].
   */
  hasEarlier: boolean;
  /**
   * Entries after `logAfter` that were dropped before the first entry
   * returned, when `logAfter` was given and the first entry's `seq` is
   * not `logAfter + 1`.
   */
  skippedCount?: number;
}

export interface JobProgress {
  bytesPerSecond: number;
  completedBytes: number;
  /**
   * Open connections; those waiting out a backoff do not count.
   */
  connections: number;
  id: string;
  totalBytes?: number;
  /**
   * Set while the job is `verifying`: bytes from the start of the file
   * hashed so far, out of `completedBytes`.
   */
  verifiedBytes?: number;
}

/**
 * `job.removed`.
 */
export interface JobRemovedEvent {
  id: string;
  seq: number;
}

/**
 * A job's state without its details; `job.state` on the wire.
 */
export type JobState = "queued" | "starting" | "resolving" | "active" | "waiting" | "verifying" | "post_processing" | "complete" | "failed" | "paused";

/**
 * `job.state`: one change of a job's state. Each change is told once, in
 * the order it happened, and each `previous` is the `current` of the
 * change before it; a client acts on `name`, `previous`, `current`,
 * `error` and `lastError`, never on the state of `job`.
 */
export interface JobStateEvent {
  /**
   * The state the job entered, as the change recorded it.
   */
  current: JobState;
  /**
   * What the change recorded about the failure: present exactly when
   * `current` is `failed`. Never read it from `job`, which may show a
   * later state.
   */
  error?: JobErrorView;
  id: string;
  /**
   * The latest view of the job, as it is when the event is sent and not
   * as it was at the change: a later change may have moved it on. Absent
   * once the job is gone.
   */
  job?: JobView;
  /**
   * What the change recorded about the failure the job waits to retry:
   * present exactly when `current` is `waiting` for a retry after a
   * failure, as the job's `lastError` is. Never read it from `job`.
   */
  lastError?: JobErrorView;
  /**
   * The job's display name at the change, so a client can tell of it
   * even when the job is gone by the time it is told.
   */
  name: string;
  /**
   * The state the job left, as the change recorded it.
   */
  previous: JobState;
  seq: number;
}

/**
 * A text of a job that has a bound, as a view and a refusal name it.
 */
export type JobText = "input" | "directory" | "errorMessage" | "mime" | "diskFullVolume" | "host" | "name" | "origin";

/**
 * `job.updated`.
 */
export interface JobUpdatedEvent {
  /**
   * The change put the job in another queue or category, so the
   * sidebar's counts changed (`job.counts`). A change of anything else,
   * a reorder or a new name among them, leaves them as they were. Absent
   * from an engine that predates it, which reads as false.
   */
  hasMoved?: boolean;
  /**
   * The job after the change.
   */
  job: JobView;
  seq: number;
}

/**
 * A job as clients see it.
 */
export interface JobView {
  /**
   * The id of its category (FEATURES F-3.3).
   */
  category: string;
  /**
   * The digests the file must match, in the order they were learned.
   */
  checksums?: ChecksumView[];
  completedAt?: number;
  completedBytes: number;
  /**
   * What the job does when a file already has its name, fixed when it
   * was added unless `job.update` changed it.
   */
  conflict: ConflictPolicy;
  /**
   * Only from `job.get` with `include: ["connections"]`.
   */
  connections?: ConnectionView[];
  /**
   * Unix seconds.
   */
  createdAt: number;
  /**
   * The texts shown cut to their bound (ARCHITECTURE §9.2): of a job
   * stored before the bounds, or what a server or the engine wrote.
   * Absent when none was cut.
   */
  cut?: CutTexts;
  /**
   * The folder its files go to, fixed when the job was added; one
   * category sorting chose follows the category until the file is named.
   */
  directory?: string;
  /**
   * Set when `pausedReason` is `disk_full` and the engine could tell
   * which volume ran out.
   */
  diskFull?: DiskFullView;
  /**
   * The job's own download limit in bytes per second; absent when it
   * has none.
   */
  downloadLimit?: number;
  /**
   * Seconds spent running, not counting the run in progress.
   */
  elapsedSeconds?: number;
  /**
   * Set when `state` is `failed`.
   */
  error?: JobErrorView;
  /**
   * Another job's download replaced this finished job's file: the job no
   * longer owns the name, so Open, Reveal, and removing it with its data
   * leave the file alone. Absent when false.
   */
  fileReplaced?: boolean;
  /**
   * Category sorting left the job in its folder, as its category's
   * would be too long (ARCHITECTURE §9.2).
   */
  folderKept?: FolderKept;
  /**
   * Whether the download can resume and run segmented; absent until the
   * source has been probed.
   */
  hasRanges?: boolean;
  /**
   * Only with `include: ["connections"]`: the connection count learned
   * for the job's host; absent when none is stored or it expired.
   */
  hostConnectionLimit?: number;
  /**
   * ULID.
   */
  id: string;
  /**
   * Only from `job.list` with `fields: "withPrefix"`: how many leading
   * characters of `id` tell the job apart from every other job, in any
   * state and in the history.
   */
  idPrefixLength?: number;
  /**
   * The URL, magnet link, or file the job was added with.
   */
  input: string;
  /**
   * The person set the category; otherwise the job's name and media
   * type give it.
   */
  isCategoryChosen: boolean;
  /**
   * A private download (FEATURES F-7.3), as chosen when it was added.
   * Absent when false.
   */
  isPrivate?: boolean;
  /**
   * The failure the job waits to retry: set exactly while `state` is
   * `waiting` with `retryAt` set after a failed attempt. Absent for a
   * wait for the network, and for a job stored before it was kept.
   */
  lastError?: JobErrorView;
  /**
   * Only from `job.get` with `include: ["log"]`.
   */
  log?: JobLogView;
  /**
   * The job's own connection limit; absent when it uses `connections.per_job`.
   */
  maxConnections?: number;
  /**
   * The media type the source reported.
   */
  mime?: string;
  name: string;
  /**
   * Set when `state` is `paused`.
   */
  pausedReason?: PausedReason;
  /**
   * Order among jobs; within a queue, lower starts first.
   */
  position?: number;
  queue: string;
  /**
   * Only from `job.get` with `include: ["request"]`.
   */
  request?: RequestView;
  /**
   * Unix seconds the next attempt starts; set only when `state` is `waiting`.
   * A time already past means the attempt is about to start.
   */
  retryAt?: number;
  /**
   * Only from `job.get` with `include: ["segments"]`.
   */
  segments?: SegmentsView;
  /**
   * Unix seconds the run in progress began; absent while the job is not running.
   */
  startedAt?: number;
  state: JobState;
  /**
   * Only with `include: ["connections"]`: how many connections the job
   * aims for now; absent unless it is downloading over ranges.
   */
  targetConnections?: number;
  totalBytes?: number;
}

/**
 * Results that list the jobs a command changed: `job.pause`,
 * `job.resume`, `job.move`, `job.retry`, `engine.pauseAll`,
 * `engine.resumeAll`. Its size does not grow with the jobs past what it
 * lists ([`listing`](crate::api::listing)).
 */
export interface JobsResult {
  /**
   * How many jobs the command changed.
   */
  changedCount?: number;
  /**
   * The ids of the first 100,000 changed jobs, in the same order; every
   * one while `changedCount` is no more.
   */
  ids?: string[];
  /**
   * The first changed jobs, in the order they changed: at most 1,000,
   * and fewer when their views would pass 4 MiB.
   */
  jobs: JobView[];
  /**
   * The first 1,000 it skipped.
   */
  skipped?: SkippedJob[];
  /**
   * How many it skipped.
   */
  skippedCount?: number;
}

/**
 * A removed job whose data the disk would not let go.
 */
export interface KeptData {
  id: string;
  /**
   * Why the disk refused.
   */
  storage: StorageErrorKind;
}

/**
 * The rule a refused limit broke.
 */
export type LimitRule = {
  max: number;
  min: number;
  name: "outOfRange";
} | {
  max: number;
  name: "tooManyPresets";
} | {
  name: "notARate";
};

/**
 * `engine.limits`: the engine's limits in effect, sent when they change.
 */
export interface LimitsEvent {
  /**
   * Download bytes per second; absent is unlimited.
   */
  download?: number;
  seq: number;
}

/**
 * `capture.listConnected`'s result.
 */
export interface ListConnectedResult {
  /**
   * Every stored connection whose browser is one of the engine's names and
   * whose extension id is one; an entry the engine's own writes would not
   * have made is left out.
   */
  connected: BrowserConnectionView[];
}

/**
 * What `job.list` answers with besides its cursor and total.
 */
export type ListFields = "ids" | "withPrefix";

/**
 * `capture.listRecent`'s result, newest capture first; a job since removed
 * is left out.
 */
export interface ListRecentResult {
  jobs: RecentJob[];
}

export interface ListResult {
  /**
   * With `fields` `ids`, the page's job ids, in its order.
   */
  ids?: string[];
  /**
   * Empty when `fields` is `ids`.
   */
  jobs: JobView[];
  /**
   * Absent on the last page; present whenever more follow, however
   * many jobs this page holds.
   */
  nextCursor?: string;
  /**
   * How many jobs the query and filters match in all; on the first
   * page only, the one asked for without a cursor, and never beside
   * `ids`.
   */
  total?: number;
  /**
   * The `ids` asked for that this page did not list. Present only
   * when `ids` was asked for and the page was cut short, so
   * `nextCursor` is present; the rest follow on the cursor.
   */
  unlisted?: string[];
}

/**
 * `job.list`'s order: by `by`, then by id, both in `direction`.
 */
export interface ListSort {
  by: SortField;
  direction: SortDirection;
}

/**
 * Why a link is refused before any protocol is asked (`data.rule` of
 * `unsupported_locator`).
 */
export type LocatorRule = {
  name: "unspecifiedAddress";
} | {
  name: "networkPath";
};

/**
 * One thing that happened to a job.
 */
export type LogEntryView = {
  /**
   * Unix seconds.
   */
  at: number;
  level: LogLevel;
  /**
   * Grows with every entry; `logAfter` takes it to fetch only newer ones.
   */
  seq: number;
} & ({
  kind: "added";
} | {
  kind: "started";
} | {
  /**
   * `to` was cut to its bound as it was stored.
   */
  isCut?: boolean;
  kind: "redirected";
  to: string;
} | {
  hasRanges: boolean;
  kind: "downloading";
  totalBytes?: number;
} | {
  count: number;
  error: JobErrorKind;
  firstAt: number;
  /**
   * `message` was cut to its bound as it was stored.
   */
  isCut?: boolean;
  kind: "connection_failed";
  message: string;
} | {
  error: JobErrorKind;
  /**
   * `message` was cut to its bound as it was stored.
   */
  isCut?: boolean;
  kind: "retrying";
  message: string;
  retryAt: number;
} | {
  kind: "offline";
} | {
  kind: "host_busy";
  retryAt: number;
} | {
  kind: "paused";
  reason: PausedReason;
} | {
  kind: "resumed";
} | {
  kind: "verifying";
} | {
  algorithms: string[];
  kind: "verified";
} | {
  algorithm: string;
  kind: "checksum_mismatch";
} | {
  kind: "completed";
} | {
  detail?: FailureDetail;
  error: JobErrorKind;
  /**
   * `message` was cut to its bound as it was stored.
   */
  isCut?: boolean;
  kind: "failed";
  message?: string;
  storage?: StorageFault;
} | {
  kind: "stopped";
} | {
  kind: "interrupted";
} | {
  kind: "retried";
} | {
  kind: "link_updated";
});

export type LogLevel = "info" | "warning" | "error";

export type LogLevel2 = "trace" | "debug" | "info" | "warn" | "error";

/**
 * An input `job.add` added no job for.
 */
export interface NotAdded {
  /**
   * Its index in `inputs`.
   */
  index: number;
  reason: NotAddedReason;
}

/**
 * Why an input added no job.
 */
export type NotAddedReason = "file_exists";

/**
 * What `job.add` does with an input an existing job already has. An input
 * given twice in one call counts once under every rule; the later rows are
 * named in the result's `repeats`.
 */
export type OnDuplicate = "error" | "add" | "skip" | "replace";

/**
 * Request options, connection limit, download limit, and conflict
 * policy, each given one
 * in place of the one of the same name: in a `job.add` entry, the shared
 * one for that job alone. `null`, and for `headers` an empty list, leaves
 * the job none of it; a field left out keeps the shared one. Cookies,
 * headers, and the referrer go only to the entry's own origin.
 */
export interface OptionsChange {
  /**
   * What the job does when a file already has its name, in place of the
   * shared policy; `overwrite` needs the job's name to be known.
   */
  conflict?: ConflictPolicy;
  /**
   * Replaces the shared `Cookie` value, or `null` to send none.
   */
  cookies?: Secret | null;
  /**
   * Replaces the shared credentials, or `null` to sign in with none.
   */
  credentials?: CredentialsParams | null;
  /**
   * 1,000 to 100,000,000,000 bytes per second for this job alone, or
   * `null` for none.
   */
  downloadLimit?: number | null;
  /**
   * Replaces the shared headers; an empty list sends none.
   */
  headers?: RequestHeader[];
  /**
   * 1 to 32 concurrent range requests, or `null` for `connections.per_job`.
   */
  maxConnections?: number | null;
  /**
   * In a `job.add` entry, its own `private`, over the shared one; `job.update` refuses it.
   */
  private?: boolean;
  /**
   * Replaces the shared referrer, or `null` to send none.
   */
  referrer?: Secret | null;
  /**
   * Replaces the shared user agent, or `null` for Bitwire's own.
   */
  userAgent?: string | null;
}

/**
 * One key of a pair, with its value as `settings.get` shows it.
 */
export interface PairMember {
  key: string;
  source: SettingSource;
  value: string;
}

/**
 * The member of a pair of keys that a refused write was checked against,
 * and where its value comes from (`data.pair` of an `invalid_input`
 * error). `keys` are the pair in the order its rule reads them: the
 * first must not be longer than, or as long as, the second.
 */
export interface PairRefusal {
  keys: string[];
  other: PairMember;
}

/**
 * What changed the proxy so that the engine deleted its saved password
 * (`proxy.passwordRemoved`, A-105, P-124).
 */
export type PasswordRemoved = "write" | "fixedLayer";

/**
 * Why a job is paused. Resume scopes match on it, so `engine.resumeAll`
 * never resumes a job the user paused individually.
 */
export type PausedReason = "disk_full" | "adapter_disabled" | "user" | "all" | "queue" | "input_required";

/**
 * What a `history.retention` value would remove by the wall clock reading
 * the engine watches, which it believes once it has watched it long
 * enough.
 */
export interface PendingExpiry {
  /**
   * The finished downloads the value would remove in all were the wall
   * clock's current reading the time, those of `count` among them. It
   * is an estimate of what goes when the watch ends: the engine then
   * believes the reading it first watched plus the running time watched,
   * which is this reading plus the running time still to watch less
   * the time the engine was off since it first watched, so more or
   * fewer may go.
   */
  count: number;
  /**
   * The engine's running time still to watch the reading for, in
   * whole seconds rounded up; the time the engine is not running does
   * not count.
   */
  remainingSeconds: number;
}

/**
 * What happened to a plugin, as `plugin.changed` reports it (PLUGINS §7.5).
 */
export type PluginChange = "installed" | "uninstalled" | "enabled" | "disabled" | "settings" | "signIn" | "updated" | "faulted";

/**
 * `plugin.changed`.
 */
export interface PluginChangedEvent {
  change: PluginChange;
  id: string;
  seq: number;
}

/**
 * What `plugin.install`, `plugin.uninstall`, `plugin.enable`,
 * `plugin.disable`, `plugin.grant`, and `plugin.revoke` answer: `{}`.
 */
export type PluginDone = Record<string, unknown>;

/**
 * An installed plugin: its id, its version, and whether it is on.
 */
export interface PluginFacts {
  /**
   * Faults in the last 24 h, counted since the engine started:
   * in memory only, none survives a restart.
   */
  faultsLast24Hours: number;
  id: string;
  isEnabled: boolean;
  version: string;
}

/**
 * `plugin.inspect`: a package read and checked, nothing installed and
 * none of its code run. Its capabilities are all `revoked` or
 * `unavailable`, and its status `disabled`.
 */
export interface PluginInspectResult {
  extensions: ExtensionView[];
  /**
   * The package's SHA-256 content digest (PLUGINS §3), lowercase hex;
   * `plugin.install` takes it back.
   */
  packageHash: string;
  plugin: PluginView;
  verification: Verification;
}

/**
 * `plugin.list`.
 */
export interface PluginListResult {
  /**
   * `plugins.allow_sideload`: whether a package may be installed from a file.
   */
  canSideload: boolean;
  plugins: PluginView[];
}

/**
 * One line of a plugin's log, redacted and cut (PLUGINS §3.2).
 */
export interface PluginLogEntry {
  /**
   * Unix seconds.
   */
  at: number;
  level: LogLevel2;
  message: string;
}

/**
 * `plugin.logs`: the log since the engine started, and its counters.
 */
export interface PluginLogsResult {
  /**
   * Calls into the plugin since the engine started.
   */
  calls: number;
  droppedEvents: number;
  entries: PluginLogEntry[];
  /**
   * Faults in the last 10 minutes.
   */
  faults: number;
  peakMemoryBytes: number;
  tasks: PluginTask[];
}

export type PluginStatus = "enabled" | "disabled" | "updateNeedsApproval" | "blocklisted" | "faulted";

/**
 * A scheduled task: name, and last and next run in Unix seconds.
 */
export interface PluginTask {
  lastRunAt?: number;
  name: string;
  nextRunAt?: number;
}

/**
 * One installed plugin, or one package `plugin.inspect` read.
 */
export interface PluginView {
  capabilities: CapabilityView[];
  description: string;
  /**
   * It declares a `ui` extension.
   */
  hasUi: boolean;
  homepage?: string;
  id: string;
  /**
   * Installed from a file rather than the registry.
   */
  isSideloaded: boolean;
  license?: string;
  name: string;
  /**
   * The manifest's first author; a sideloaded package's is never verified.
   */
  publisher?: Publisher;
  status: PluginStatus;
  version: string;
}

/**
 * The managed policy in effect (ARCHITECTURE §12.4), absent when the
 * machine has none.
 */
export interface PolicyView {
  /**
   * What the engine left out, so an administrator can see a key a
   * policy names for another version.
   */
  ignoredKeys: IgnoredSetting[];
  /**
   * The file or registry key it was read from.
   */
  origin: string;
}

/**
 * How much a part reserves up front (`storage.preallocate`).
 */
export type Preallocate = "auto" | "full" | "none";

/**
 * One row of the add, with what decides its name and its folder.
 */
export interface PreviewInput {
  /**
   * The row's own category id, in place of the shared one.
   */
  category?: string;
  /**
   * The row's own policy, in place of the shared one; `overwrite` needs
   * `name`.
   */
  conflict?: ConflictPolicy;
  /**
   * The row's URL, magnet link, or absolute file path.
   */
  input: string;
  /**
   * The row's add key, as `job.add` takes it, so a row sends the same
   * fields to both. Never read here, and never refused.
   */
  key?: string;
  /**
   * The media type `job.probe` found, which category sorting places a
   * file by once its name has no extension the categories know.
   */
  mime?: string;
  /**
   * The name the person typed, as `job.add` takes it.
   */
  name?: string;
  /**
   * The name `job.probe` found, taken while the row has no `name`.
   */
  suggestedName?: string;
}

/**
 * `job.previewNames`'s result.
 */
export interface PreviewNamesResult {
  /**
   * One answer for each of `inputs`, in order.
   */
  names: RowPreview[];
}

/**
 * What every row takes unless it has its own, as `job.add`'s options.
 */
export interface PreviewOptions {
  category?: string;
  conflict?: ConflictPolicy;
  directory?: string;
  queue?: string;
}

/**
 * What a probe's response said: its status and the headers it sent, in order.
 */
export interface ProbeResponse {
  /**
   * The origin (`https://cdn.example.net`) of the site that answered, when
   * redirects ended on another site than the link's. Never a path, a
   * query, or a login, which can carry a secret. Within an origin's bound,
   * so one stored before the bounds is cut as it is read.
   */
  answeredBy?: string;
  headers: ResponseHeader[];
  /**
   * How many headers past the cap, or with a name too long, are not listed.
   */
  omittedHeaders?: number;
  status: number;
}

export interface ProbeResult {
  /**
   * The texts the server gave past their bound, cut: `name`, `mime`.
   */
  cut?: CutTexts;
  /**
   * Whether the download can resume and run segmented.
   */
  hasRanges: boolean;
  mime?: string;
  /**
   * A checksum found in a sidecar file next to the URL; looked for only
   * while `checksum.sidecar_discovery` is on.
   */
  publishedChecksum?: PublishedChecksum;
  size?: number;
  suggestedName?: string;
}

/**
 * `job.progress`: jobs that moved since the last one, coalesced per
 * subscriber every 250 ms.
 */
export interface ProgressEvent {
  jobs: JobProgress[];
  seq: number;
}

/**
 * How the engine talks to a manual proxy (`proxy.manual.type`).
 */
export type ProxyKind = "http" | "https" | "socks5";

/**
 * Where the engine takes its proxy from (`proxy.mode`).
 */
export type ProxyMode = "system" | "manual" | "none";

/**
 * Which proxy applies to a URL (`proxy.resolveFor`).
 */
export type ProxyRoute = {
  kind: "direct";
} | {
  host: string;
  kind: "manual";
  password?: Secret;
  port: number;
  type: ProxyKind;
  user?: string;
} | {
  kind: "unusable";
};

/**
 * A checksum published next to a download.
 */
export interface PublishedChecksum {
  /**
   * `algorithm:hex`, as `job.add` takes it in `publishedChecksum`.
   */
  checksum: string;
  /**
   * The sidecar file it was read from.
   */
  url: string;
}

export interface Publisher {
  isVerified: boolean;
  name: string;
}

/**
 * The limit a refused query went past (`data.queryLimit`).
 */
export type QueryLimit = {
  maxBytes: number;
  name: "tooLong";
} | {
  max: number;
  name: "tooManyWords";
};

/**
 * The `queue.changed` notification; `queue` is absent once it is removed.
 */
export interface QueueChangedEvent {
  id: string;
  queue?: QueueView;
  seq: number;
}

/**
 * `queue.list` and `queue.move`: the default queue first, then the others
 * in the order `queue.move` gave them; a new queue goes last.
 */
export interface QueueListResult {
  queues: QueueView[];
}

/**
 * A queue as clients see it.
 */
export interface QueueView {
  /**
   * Folder for jobs added without one; absent uses `storage.default_dir`.
   */
  directory?: string;
  /**
   * Bytes per second its jobs download at most together; absent is
   * unlimited.
   */
  downloadLimit?: number;
  /**
   * ULID.
   */
  id: string;
  /**
   * The default queue, which cannot be removed.
   */
  isDefault: boolean;
  isPaused: boolean;
  /**
   * Jobs it runs at once.
   */
  maxActive: number;
  name: string;
}

/**
 * A captured job as `capture.listRecent` shows it: its name, progress, and
 * state, and nothing else.
 */
export interface RecentJob {
  completedBytes: number;
  /**
   * ULID.
   */
  id: string;
  name: string;
  state: JobState;
  totalBytes?: number;
}

/**
 * Which `invalid_input` refusal it is, beyond the code.
 */
export type RefusalDetail = "torrents_unavailable" | "folder_not_unicode" | "read_only" | "password_empty" | "password_too_long" | "user_not_set";

/**
 * What refused the batch of a `failed` job.
 */
export type RefusedBy = "store" | "disk" | "engine";

/**
 * The rule a refused value broke (`data.rule`), told apart by its `name`.
 */
export type RefusedRule = LimitRule | RetentionRule | LocatorRule | FolderRule;

/**
 * What to do when the stored bytes cannot be confirmed against the source
 * (`resume.on_remote_change`, ARCHITECTURE §7.3).
 */
export type RemoteChange = "restart" | "fail" | "trust";

/**
 * The jobs named in `ids` that a command left as they were. A command
 * given a `filter` passes over such jobs and lists none.
 */
export interface RemoveResult {
  /**
   * Removed jobs whose file would not go to the Trash, or whose part
   * would not be deleted: the data stays where it was, and `undo`
   * brings the job back. The first 1,000.
   */
  dataKept?: KeptData[];
  /**
   * How many removed jobs kept their data so.
   */
  dataKeptCount?: number;
  /**
   * The ids of the first 100,000 removed jobs, in order; every one
   * while `removedCount` is no more.
   */
  ids?: string[];
  /**
   * How many jobs were removed.
   */
  removedCount?: number;
  /**
   * The first 1,000 it skipped.
   */
  skipped?: SkippedJob[];
  /**
   * How many it skipped.
   */
  skippedCount?: number;
  /**
   * How many of their files went to the Trash.
   */
  trashedCount?: number;
  /**
   * For `job.restore`, which can bring the removed jobs back for 60 s
   * and until the engine stops. Absent when none can come back: jobs
   * whose unfinished data was deleted, and every forgotten job.
   */
  undo?: string;
}

/**
 * A row left out as a repeat of an earlier row of the same call.
 */
export interface Repeat {
  /**
   * Its index in `inputs`.
   */
  index: number;
  /**
   * The earlier row in the same call that it repeats.
   */
  of: number;
}

/**
 * One extra request header.
 */
export interface RequestHeader {
  /**
   * A token, such as `Authorization`; not a header Bitwire sets itself,
   * nor `Cookie`, `User-Agent`, or `Referer`, which have their own options.
   */
  name: string;
  /**
   * Printable ASCII.
   */
  value: Secret;
}

/**
 * The HTTP method a job's requests use. A download only reads, so it is `GET`.
 */
export type RequestMethod = "GET";

/**
 * Cookies, headers, user agent, referrer, and credentials for a request.
 * They are stored encrypted; cookies, headers, and credentials go only to
 * the input's own origin (scheme, host, and port).
 */
export interface RequestParams {
  /**
   * The `Cookie` header's value, such as `session=abc; theme=dark`.
   */
  cookies?: Secret;
  /**
   * How to sign in when the server asks.
   */
  credentials?: CredentialsParams;
  /**
   * Extra request headers, in order; a name may repeat.
   */
  headers?: RequestHeader[];
  /**
   * An `http` or `https` URL sent as `Referer`, without its fragment.
   * It can name a private page, so it is a secret like the cookies.
   */
  referrer?: Secret;
  /**
   * Replaces Bitwire's own `User-Agent`.
   */
  userAgent?: string;
}

/**
 * What a job's requests carry, as `job.get` with `include: ["request"]`
 * shows it. It has no field for a header or cookie value, nor for a user
 * name, password, or token, so no secret can reach it (ARCHITECTURE §12.2).
 */
export interface RequestView {
  /**
   * Absent when the job sends no cookies.
   */
  cookies?: CookiesView;
  /**
   * Absent when the job has no credentials.
   */
  credentials?: CredentialsView;
  /**
   * The extra headers' names, in order; a repeated name repeats.
   */
  headerNames?: string[];
  /**
   * The last probe's status and headers, with the value of every header
   * that may be secret withheld; absent until the job is probed.
   */
  lastResponse?: ProbeResponse;
  /**
   * The method the job's requests use; absent for an input that is not
   * fetched over HTTP.
   */
  method?: RequestMethod;
  /**
   * The referrer's origin alone, such as `https://example.com`: its path
   * and query can name a private page, so they stay sealed like the
   * cookies. The origin is what every other site is sent anyway.
   */
  referrerOrigin?: string;
  /**
   * Absent when Bitwire sends its own.
   */
  userAgent?: string;
}

/**
 * One response header: its name, and its value unless it may be secret.
 */
export interface ResponseHeader {
  /**
   * How many lines carried this name, when more than one; `value` is the
   * first line's.
   */
  count?: number;
  /**
   * The value was longer than the cap and `value` is its start.
   */
  isValueCut?: boolean;
  name: string;
  /**
   * Absent when the header may hold a secret, or its value is not text.
   */
  value?: string;
}

/**
 * What `job.restore` answers. Its size does not grow with the jobs past
 * what it lists ([`listing`](crate::api::listing)).
 */
export interface RestoreResult {
  /**
   * Why the batch that did not come back failed, as a refused call
   * says it; absent when every job came back.
   */
  error?: RpcError;
  /**
   * Ids of the first 100,000 restored jobs whose files did not come
   * back: a file has the name now, so the file stays in the Trash, or
   * the Trash no longer holds it.
   */
  filesNotRestored: string[];
  /**
   * How many restored jobs' files did not come back.
   */
  filesNotRestoredCount?: number;
  /**
   * The ids of the first 100,000 restored jobs, in the same order; every
   * one while `restoredCount` is no more.
   */
  ids?: string[];
  /**
   * The first restored jobs, in the order they were removed: at most 1,000,
   * and fewer when their views would pass 4 MiB.
   */
  jobs: JobView[];
  /**
   * How many jobs did not come back because a batch failed (`error`
   * says why); the same `undo` brings them back while its window is
   * open, and they keep their names until then.
   */
  remainingCount?: number;
  /**
   * How many jobs came back.
   */
  restoredCount?: number;
}

/**
 * `events.resync`: events were dropped; re-fetch with `job.list`.
 */
export interface ResyncEvent {
  seq: number;
}

/**
 * The rule a refused `history.retention` broke, so a client can word it.
 */
export type RetentionRule = {
  name: "notARetention";
} | {
  name: "notACount";
} | {
  name: "tooLarge";
  range: CountRange;
} | {
  name: "tooSmall";
  range: CountRange;
};

/**
 * What a policy counts.
 */
export type RetentionUnit = "days" | "items";

/**
 * How much a capability risks, as the install review shows it.
 */
export type RiskLevel = "low" | "medium" | "high";

/**
 * What an add would do to one row. The call refuses no row: a row the
 * add would refuse carries the refusal in `error` (P-40).
 */
export type RowPreview = {
  /**
   * The refusal `job.add` would give the row, with `name` `refused`:
   * today a file path, its folder and name together, past a job's
   * folder bound.
   */
  error?: RpcError;
  /**
   * Category sorting would put the row's file in a folder past a job's
   * bound, so the add keeps the folder it has without its category's.
   */
  folderKept?: FolderKept;
} & ({
  kind: "save_as";
  name: string;
  numbered: boolean;
} | {
  kind: "replace";
  name: string;
} | {
  kind: "left_out";
} | {
  kind: "will_fail";
  policy: ConflictPolicy;
} | {
  kind: "folder_in_the_way";
} | {
  kind: "unnamed";
} | {
  kind: "invalid_name";
} | {
  kind: "refused";
});

/**
 * A refused call. `data` is kept as sent, so a client passes on what a
 * newer engine adds; the engine always sends an [`ErrorData`].
 */
export interface RpcError {
  /**
   * A code from ARCHITECTURE §9.3.
   */
  code: number;
  data?: ErrorData;
  /**
   * The reason alone, for people; clients tell refusals apart by
   * `code` and `data`, which the message never repeats.
   */
  message: string;
}

/**
 * An input answered with the job its key already added.
 */
export interface SameAdd {
  /**
   * The job's id.
   */
  id: string;
  /**
   * Its index in `inputs`.
   */
  index: number;
}

/**
 * What a connection may call (ARCHITECTURE §9.1). Scopes are not ordered:
 * a token carries the set of them it may be granted.
 */
export type Scope = "capture" | "read" | "control" | "admin";

/**
 * A secret: stored encrypted, never logged or reported back.
 */
export type Secret = string;

/**
 * The bytes of a job's file that are written.
 */
export interface SegmentsView {
  /**
   * Present when the exact ranges were more than 4,096 a list: both are
   * read in cells of this many bytes, a cell complete only when all of
   * it is and failed when any of it is.
   */
  cellBytes?: number;
  /**
   * `[start, end)` pairs, in order, not touching.
   */
  complete: number[][];
  /**
   * `[start, end)` of blocks whose bytes failed a per-chunk checksum and
   * are not written again yet, in order, not touching; never complete.
   */
  failed?: number[][];
  /**
   * Absent while the size is unknown.
   */
  size?: number;
}

/**
 * The layer a setting's value comes from (ARCHITECTURE §12.4), lowest first.
 */
export type SettingLayer = "default" | "file" | "stored" | "environment" | "flag" | "policy";

/**
 * The key a refused change named and the layer that fixes its value
 * (`data.locked` of an `invalid_input` error).
 */
export interface SettingLocked {
  key: string;
  layer: SettingLayer;
}

/**
 * Where one setting's value comes from.
 */
export interface SettingSource {
  layer: SettingLayer;
  /**
   * The file path, variable name, or `--set` that holds the value;
   * absent for defaults and stored values.
   */
  origin?: string;
}

/**
 * The `settings.changed` notification.
 */
export interface SettingsChangedEvent {
  seq: number;
  settings: SettingsView;
}

/**
 * Every engine setting in effect; also the `settings.changed` payload.
 */
export interface SettingsView {
  /**
   * When the add dialog shows for a captured download.
   */
  "capture.dialog": CaptureDialog;
  /**
   * Captured downloads larger than this are taken over; shown as
   * `settings.get` shows every size.
   */
  "capture.min_size": string;
  "capture.site_rules": SiteRuleView[];
  /**
   * The built-in categories, each once, in the order they are matched.
   */
  "categories.builtin": CategorySetting[];
  /**
   * The person's categories, matched before the built-in ones.
   */
  "categories.user": CategorySetting[];
  /**
   * Whether `job.probe` looks for a checksum file published next to the URL.
   */
  "checksum.sidecar_discovery": boolean;
  /**
   * Whether the desktop app watches the clipboard for links to offer.
   */
  "clipboard.enabled": boolean;
  /**
   * The file extensions the clipboard monitor offers, lowercase and without a dot.
   */
  "clipboard.extensions": string[];
  "connections.global": number;
  "connections.min_segment": string;
  "connections.per_host": number;
  "connections.per_job": number;
  "connections.read_timeout": string;
  "connections.stall_after": string;
  /**
   * Whether no download folder is set because the system's own is a
   * folder whose name is not valid Unicode; `storage.default_dir` is
   * then empty, and an add with no folder is refused (#598). Absent
   * when false.
   */
  defaultDirUnusable?: boolean;
  /**
   * How long the engine runs with no client and no work before it
   * exits, such as `"10m"`, or `"never"`.
   */
  "engine.idle_exit": string;
  /**
   * Whether torrent DHT peer discovery is enabled. Experimental: the
   * value is stored and listed, and the engine's torrent sessions do
   * not consult it yet.
   */
  "experimental.torrent_dht": boolean;
  /**
   * How long finished downloads stay in the history: `"forever"`,
   * `"30d"`, or `"500 items"`.
   */
  "history.retention": string;
  /**
   * The engine's download limit per second, such as `"5MB"`; absent is
   * unlimited.
   */
  "limits.download"?: string;
  /**
   * The limits per second the tray and status bar offer, slowest first.
   */
  "limits.presets"?: string[];
  /**
   * Whether a plugin may be installed from a file.
   */
  "plugins.allow_sideload": boolean;
  /**
   * The managed policy, when the machine has one.
   */
  policy?: PolicyView;
  /**
   * What goes direct, in canonical form and in order: hosts, `*.domain`
   * or `.domain`, addresses, and CIDR ranges.
   */
  "proxy.bypass": string[];
  /**
   * The manual proxy's host name or IP address; absent until set.
   */
  "proxy.manual.host"?: string;
  /**
   * Whether the credential store holds the manual proxy's password, set
   * by `proxy.setPassword`; read only, and never in `settings.patch`.
   */
  "proxy.manual.passwordSaved": boolean;
  /**
   * The manual proxy's port; absent until set.
   */
  "proxy.manual.port"?: number;
  "proxy.manual.type": ProxyKind;
  /**
   * The user name the manual proxy signs in with; absent until set.
   */
  "proxy.manual.user"?: string;
  /**
   * Where connections take their proxy from.
   */
  "proxy.mode": ProxyMode;
  /**
   * Why the engine deleted the last saved password, until a new one is
   * saved or `proxy.manual.user` is emptied; read only, and absent while
   * there is no such fact.
   */
  "proxy.passwordRemoved"?: PasswordRemoved;
  /**
   * Whether a SOCKS5 proxy looks up the names of targets.
   */
  "proxy.remote_dns": boolean;
  "resume.on_remote_change": RemoteChange;
  "retry.base": string;
  "retry.cap": string;
  "retry.max_after": string;
  "retry.max_attempts": number;
  /**
   * The layer each setting above comes from, by its key.
   */
  sources: Record<string, SettingSource>;
  /**
   * What the engine's start left out, each once; absent when nothing.
   */
  startWarnings?: StartWarning[];
  /**
   * What a job does when a file already has its name.
   */
  "storage.conflict": ConflictPolicy;
  "storage.default_dir": string;
  "storage.preallocate": Preallocate;
  /**
   * Whether a job with no folder of its own or its queue's goes to its
   * category's folder.
   */
  "storage.sort_by_category": boolean;
  /**
   * Whether a crash writes a report on this machine, kept there and
   * sent nowhere (FEATURES F-7.3).
   */
  "telemetry.crash_reports": boolean;
  /**
   * Hosts whose certificates are not checked: exact host names or IP
   * addresses in canonical form, sorted.
   */
  "tls.insecure_hosts": string[];
  "update.channel": UpdateChannel;
  /**
   * Whether the desktop app looks for updates by itself.
   */
  "update.check": boolean;
  /**
   * The welcome flow last finished or skipped; 0 until one is.
   */
  "welcome.version": number;
}

/**
 * A changed setting's value, as `settings.get` writes it.
 */
export type ShownValue = number | boolean | string;

/**
 * Whether a site always captures or never.
 */
export type SiteRule = "always" | "never";

/**
 * `capture.setSiteRule`'s rule: `default` leaves the site to the global
 * default, removing any rule it had.
 */
export type SiteRuleChoice = "always" | "never" | "default";

/**
 * One site's capture rule.
 */
export interface SiteRuleView {
  rule: SiteRule;
  site: string;
}

/**
 * How many bytes a refused value held, and the most it may hold.
 */
export interface SizeExceeded {
  bytes: number;
  maxBytes: number;
}

/**
 * Why a command left a job named in `ids` as it was.
 */
export type SkipReason = "gone" | "not_allowed" | "state_changed" | "failed";

export interface SkippedJob {
  id: string;
  reason: SkipReason;
  /**
   * With `failed` only.
   */
  refused?: RefusedBy;
}

export type SortDirection = "ascending" | "descending";

/**
 * What `job.list` sorts by (FEATURES §5 "Sorting and order").
 */
export type SortField = "added" | "name" | "size" | "state" | "checksum" | "position";

/**
 * What the engine's start left out of the settings, as typed data for a
 * client to word (ARCHITECTURE §12.4).
 */
export type StartWarning = {
  keys: string[];
  kind: "settings_pair_refused";
} | {
  kind: "builtin_category_set_aside";
  names: string[];
} | {
  kind: "config_not_private";
  path: string;
  reason?: string;
};

export interface StateCount {
  count: number;
  state: JobState;
}

export type StateGroup = "finished" | "unfinished";

/**
 * What went wrong on disk; `NoSpace` pauses jobs with `disk_full`.
 */
export type StorageErrorKind = "no_space" | "permission_denied" | "not_found" | "unknown_part" | "other" | "already_exists" | "is_folder" | "part_linked" | "not_empty" | "not_a_directory" | "io";

/**
 * A failure on disk as a client is told it: what went wrong, and the
 * name of the file without its folder.
 */
export interface StorageFault {
  file?: string;
  kind: StorageErrorKind;
}

export interface SubscribeResult {
  subscription: number;
}

/**
 * Why `fs.freeSpace` did not measure a folder.
 */
export type Unmeasured = "networkPath";

/**
 * Which releases the desktop app offers (`update.channel`).
 */
export type UpdateChannel = "stable" | "beta";

/**
 * Who vouches for a package. This engine does not check signatures yet,
 * so every sideloaded package is `unsigned`, whatever it carries.
 */
export type Verification = "verified" | "signed" | "unsigned";

/**
 * `api.hello` params.
 */
export interface ApiHelloParams {
  client: ClientInfo;
  /**
   * The scope asked for. The engine grants it if it is one the token
   * may be granted, and refuses the hello if not; when absent or `null`,
   * the token's default.
   */
  scope?: Scope;
  token: string;
  /**
   * API versions the client speaks.
   */
  versions: number[];
}

/**
 * `engine.setLimits` params.
 */
export interface EngineSetLimitsParams {
  /**
   * 1,000 to 100,000,000,000 bytes per second, or `null` for unlimited.
   */
  download?: number | null;
}

/**
 * `job.get` params.
 */
export interface JobGetParams {
  id: string;
  /**
   * Extra parts of the job to return.
   */
  include?: Include[];
  /**
   * With `include: ["log"]`: only entries whose `seq` is greater.
   */
  logAfter?: number;
}

/**
 * `job.input` params.
 */
export interface JobInputParams {
  id: string;
}

/**
 * `job.list` params.
 */
export interface JobListParams {
  /**
   * Only jobs added before this, in Unix seconds.
   */
  addedBefore?: number;
  /**
   * Only jobs added at or after this, in Unix seconds.
   */
  addedSince?: number;
  /**
   * Only jobs in this category.
   */
  category?: string;
  /**
   * `nextCursor` from the previous page of the same order.
   */
  cursor?: string;
  /**
   * `ids` to answer with the page's job ids instead of its jobs, paged
   * by the same cursor; `withPrefix` to answer with its jobs, each with
   * `idPrefixLength`.
   */
  fields?: ListFields;
  /**
   * Only jobs whose id starts with this: 4 to 26 characters of Crockford
   * base32, in either case, so no `I`, `L`, `O`, or `U`. Every job
   * matches, in any state and in the history.
   */
  idPrefix?: string;
  /**
   * Only these jobs, by id; 1 to 1,000 of them. An id of no job, as of
   * one removed, matches none.
   */
  ids?: string[];
  /**
   * 1 to 1,000; defaults to 100. A page of jobs may hold fewer, when
   * their views would pass the listing's bytes, and still give
   * `nextCursor` (ARCHITECTURE §9.2).
   */
  limit?: number;
  /**
   * Only jobs of at most this many bytes in all; leaves out jobs of
   * unknown size.
   */
  maxSize?: number;
  /**
   * Only jobs of at least this many bytes in all; leaves out jobs of
   * unknown size.
   */
  minSize?: number;
  /**
   * Only jobs with a word starting with every word of this, ignoring
   * case and accents (FEATURES F-3.4): words of the name, of the URL
   * decoded with its host in Unicode, or of the file's path. A word is
   * a run of letters, digits, and marks, and a run of a script written
   * without spaces matches any stretch of it; everything else separates
   * words and means nothing more, so a query without words lists no
   * jobs.
   */
  query?: string;
  /**
   * Only jobs in this queue, by id.
   */
  queue?: string;
  /**
   * The order; by id, so oldest first, when absent.
   */
  sort?: ListSort;
  /**
   * Only jobs in one of these states; at least one.
   */
  states?: JobState[];
}

/**
 * `job.checkDuplicates` params.
 */
export interface JobCheckDuplicatesParams {
  /**
   * The rows of one add, in order, each a URL, magnet link, or absolute
   * file path as `job.add` takes it. At most [`MAX_DUPLICATE_ROWS`].
   */
  inputs: string[];
}

/**
 * `job.probe` params.
 */
export interface JobProbeParams {
  input: string;
  /**
   * What the probe sends, checked and sent as `job.add` would; never stored.
   */
  options?: RequestParams;
}

/**
 * `job.previewNames` params.
 */
export interface JobPreviewNamesParams {
  /**
   * The rows of one add, in order: a row's name is numbered around the
   * names of the rows before it. At most [`MAX_PREVIEW_ROWS`].
   */
  inputs: PreviewInput[];
  options?: PreviewOptions;
}

/**
 * `job.add` params.
 */
export interface JobAddParams {
  /**
   * URLs, magnet links, or absolute file paths, one job each; an entry
   * also gives that job's name or checksum. At most 10,000; more is
   * refused with `data.maxRows`, and nothing is added.
   */
  inputs: AddInput[];
  onDuplicate?: OnDuplicate;
  options?: AddOptions;
}

/**
 * `job.pause` params.
 */
export interface JobPauseParams {
  /**
   * Every job that matches now, except those the command does not apply
   * to in their state.
   */
  filter?: JobFilter;
  /**
   * These jobs, at most 250,000. A job that is gone, or that the
   * command does not apply to in its state, is skipped and listed in
   * the result's `skipped`; the others change.
   */
  ids?: string[];
}

/**
 * `job.resume` params.
 */
export interface JobResumeParams {
  /**
   * Every job that matches now, except those the command does not apply
   * to in their state.
   */
  filter?: JobFilter;
  /**
   * These jobs, at most 250,000. A job that is gone, or that the
   * command does not apply to in its state, is skipped and listed in
   * the result's `skipped`; the others change.
   */
  ids?: string[];
}

/**
 * `job.remove` params.
 */
export interface JobRemoveParams {
  /**
   * `true` moves finished files to the Trash and deletes unfinished data;
   * `false` leaves both. Without it, finished files stay and unfinished
   * data, which nothing else can open, is deleted.
   */
  deleteData?: boolean;
  /**
   * The state group the person confirmed every job in. A job in the
   * other group by the time it is removed stays, skipped as
   * `state_changed`, so `deleteData` never trashes a file nobody was
   * asked about. Without it, each job is removed as it is then.
   */
  expect?: StateGroup;
  /**
   * Every job that matches now, except those the command does not apply
   * to in their state.
   */
  filter?: JobFilter;
  /**
   * These jobs, at most 250,000. A job that is gone, or that the
   * command does not apply to in its state, is skipped and listed in
   * the result's `skipped`; the others change.
   */
  ids?: string[];
  /**
   * `undo` from an earlier `job.remove` whose window is still open: the
   * jobs this call removes join it, so one Undo brings back what a
   * client removed in several calls, and its 60 s window starts again
   * when this call ends. One whose window closed is `not_found`, and nothing
   * changes.
   */
  undo?: string;
}

/**
 * `job.restore` params.
 */
export interface JobRestoreParams {
  /**
   * `undo` from the `job.remove` result.
   */
  undo: string;
}

/**
 * `job.update` params.
 */
export interface JobUpdateParams {
  /**
   * A category's id, set by hand, or `null` for the one the job's name
   * and media type give. The only change a finished job takes.
   */
  category?: string | null;
  /**
   * The file's checksum, written as in `job.add`, or `null` to remove it.
   * Replaces the one given before; checksums from the server stay.
   */
  checksum?: string | null;
  /**
   * What the job does when a file already has its name; `overwrite`
   * needs the job's name to be known, or `name` in the same update.
   */
  conflict?: ConflictPolicy;
  /**
   * Replaces the `Cookie` value, or `null` to remove it.
   */
  cookies?: Secret | null;
  /**
   * Replaces the credentials, or `null` to remove them.
   */
  credentials?: CredentialsParams | null;
  /**
   * Absolute folder; the partial file moves there.
   */
  directory?: string;
  /**
   * 1,000 to 100,000,000,000 bytes per second, or `null` to remove the
   * job's own limit. Applies to a running download at once.
   */
  downloadLimit?: number | null;
  /**
   * Replaces the job's extra headers; an empty list removes them.
   */
  headers?: RequestHeader[];
  id: string;
  /**
   * 1 to 32 concurrent range requests, or `null` for `connections.per_job`.
   */
  maxConnections?: number | null;
  /**
   * The file's name in its folder.
   */
  name?: string;
  /**
   * Queue id.
   */
  queue?: string;
  /**
   * Replaces the referrer, or `null` to send none.
   */
  referrer?: Secret | null;
  /**
   * Replaces the user agent, or `null` for Bitwire's own.
   */
  userAgent?: string | null;
}

/**
 * `job.retry` params.
 */
export interface JobRetryParams {
  /**
   * Every job that matches now, except those the command does not apply
   * to in their state.
   */
  filter?: JobFilter;
  /**
   * These jobs, at most 250,000. A job that is gone, or that the
   * command does not apply to in its state, is skipped and listed in
   * the result's `skipped`; the others change.
   */
  ids?: string[];
  /**
   * Drops the bytes already fetched and starts over (Re-download).
   */
  isRestart?: boolean;
}

/**
 * `job.refreshSource` params.
 */
export interface JobRefreshSourceParams {
  id: string;
  /**
   * The URL that replaces the expired one.
   */
  input: string;
}

/**
 * `job.forget` params.
 */
export interface JobForgetParams {
  /**
   * Every job that matches now, except those the command does not apply
   * to in their state.
   */
  filter?: JobFilter;
  /**
   * These jobs, at most 250,000. A job that is gone, or that the
   * command does not apply to in its state, is skipped and listed in
   * the result's `skipped`; the others change.
   */
  ids?: string[];
}

/**
 * `job.move` params.
 */
export interface JobMoveParams {
  /**
   * Just before this job; not with `to`.
   */
  before?: string;
  /**
   * Every job that matches now, except those the command does not apply
   * to in their state.
   */
  filter?: JobFilter;
  /**
   * These jobs, at most 250,000. A job that is gone, or that the
   * command does not apply to in its state, is skipped and listed in
   * the result's `skipped`; the others change.
   */
  ids?: string[];
  /**
   * Queue id.
   */
  queue?: string;
  /**
   * First or last of their queue.
   */
  to?: Edge;
}

/**
 * `fs.freeSpace` params.
 */
export interface FsFreeSpaceParams {
  /**
   * Absolute folder.
   */
  directory?: string;
  /**
   * ULID; absent means the default queue.
   */
  queue?: string;
}

/**
 * `queue.create` params.
 */
export interface QueueCreateParams {
  /**
   * Absolute folder.
   */
  directory?: string;
  /**
   * 1,000 to 100,000,000,000 bytes per second; absent is unlimited.
   */
  downloadLimit?: number;
  /**
   * 1 to 32.
   */
  maxActive: number;
  /**
   * 1 to 64 characters, unlike any other queue's name.
   */
  name: string;
}

/**
 * `queue.update` params.
 */
export interface QueueUpdateParams {
  /**
   * An absolute folder, or `null` to use `storage.default_dir`.
   */
  directory?: string | null;
  /**
   * 1,000 to 100,000,000,000 bytes per second, or `null` for unlimited.
   */
  downloadLimit?: number | null;
  id: string;
  maxActive?: number;
  name?: string;
}

/**
 * `queue.remove` params.
 */
export interface QueueRemoveParams {
  id: string;
}

/**
 * `queue.pause` params.
 */
export interface QueuePauseParams {
  id: string;
}

/**
 * `queue.resume` params.
 */
export interface QueueResumeParams {
  id: string;
}

/**
 * `queue.move` params.
 */
export interface QueueMoveParams {
  /**
   * Queue id; not with `to`.
   */
  before?: string;
  id: string;
  to?: Edge;
}

/**
 * `settings.patch` params.
 */
export interface SettingsPatchParams {
  /**
   * When the add dialog shows for a captured download.
   */
  "capture.dialog"?: CaptureDialog;
  /**
   * The auto-capture size threshold, such as `"1 MiB"`.
   */
  "capture.min_size"?: string;
  /**
   * The whole list of site rules, replacing the one in effect; a site
   * listed twice keeps its last rule.
   */
  "capture.site_rules"?: SiteRuleView[];
  /**
   * Every built-in category once, replacing the list in effect.
   */
  "categories.builtin"?: CategorySetting[];
  /**
   * At most 64 categories, replacing the list in effect.
   */
  "categories.user"?: CategorySetting[];
  "checksum.sidecar_discovery"?: boolean;
  "clipboard.enabled"?: boolean;
  "clipboard.extensions"?: string[];
  "connections.global"?: number;
  "connections.min_segment"?: string;
  "connections.per_host"?: number;
  "connections.per_job"?: number;
  "connections.read_timeout"?: string;
  "connections.stall_after"?: string;
  /**
   * 1 minute to 24 hours, such as `"10m"`, or `"never"`.
   */
  "engine.idle_exit"?: string;
  "experimental.torrent_dht"?: boolean;
  /**
   * `"forever"`, `"<N>d"` for 1 to 36500 days, or `"<N> items"` for 1 to
   * 1000000 of the newest finished downloads.
   */
  "history.retention"?: string;
  /**
   * 1KB to 100GB per second, or `null` for unlimited.
   */
  "limits.download"?: string | null;
  /**
   * At most 8 limits, each 1KB to 100GB per second; the whole list,
   * replacing the one in effect.
   */
  "limits.presets"?: string[];
  "plugins.allow_sideload"?: boolean;
  /**
   * At most 256 entries; the whole list, replacing the one in effect.
   */
  "proxy.bypass"?: string[];
  /**
   * At most 253 bytes, or an IP address; `null` unsets it.
   */
  "proxy.manual.host"?: string | null;
  /**
   * 1 to 65535; `null` unsets it.
   */
  "proxy.manual.port"?: number | null;
  "proxy.manual.type"?: ProxyKind;
  /**
   * At most 256 bytes; `null` unsets it.
   */
  "proxy.manual.user"?: string | null;
  "proxy.mode"?: ProxyMode;
  "proxy.remote_dns"?: boolean;
  "resume.on_remote_change"?: RemoteChange;
  "retry.base"?: string;
  "retry.cap"?: string;
  "retry.max_after"?: string;
  "retry.max_attempts"?: number;
  "storage.conflict"?: ConflictPolicy;
  "storage.default_dir"?: string;
  "storage.preallocate"?: Preallocate;
  "storage.sort_by_category"?: boolean;
  "telemetry.crash_reports"?: boolean;
  /**
   * The whole list, replacing the one in effect.
   */
  "tls.insecure_hosts"?: string[];
  "update.channel"?: UpdateChannel;
  "update.check"?: boolean;
  /**
   * The welcome flow last finished or skipped.
   */
  "welcome.version"?: number;
}

/**
 * `settings.reset` params.
 */
export interface SettingsResetParams {
  /**
   * The keys to reset, such as `connections.per_job`; every one but the categories and `welcome.version` when absent.
   */
  keys?: string[];
}

/**
 * `proxy.setPassword` params.
 */
export interface ProxySetPasswordParams {
  /**
   * 1 to 1,024 bytes, kept in the credential store in place of any saved before.
   */
  password: Secret;
}

/**
 * `proxy.resolveFor` params.
 */
export interface ProxyResolveForParams {
  /**
   * The URL the proxy would carry.
   */
  url: string;
}

/**
 * `history.countExpired` params.
 */
export interface HistoryCountExpiredParams {
  retention: string;
}

/**
 * `events.subscribe` params.
 */
export interface EventsSubscribeParams {
  /**
   * Event names to receive; all of them when absent. `events.resync` is
   * always delivered.
   */
  kinds?: string[];
}

/**
 * `events.unsubscribe` params.
 */
export interface EventsUnsubscribeParams {
  subscription: number;
}

/**
 * `capture.connect` params.
 */
export interface CaptureConnectParams {
  browser: string;
  extensionId: string;
}

/**
 * `capture.listRecent` params.
 */
export interface CaptureListRecentParams {
  /**
   * How many jobs to list; [`DEFAULT_RECENT`] when absent, at most
   * [`MAX_RECENT`].
   */
  limit?: number;
}

/**
 * `capture.setSiteRule` params.
 */
export interface CaptureSetSiteRuleParams {
  rule: SiteRuleChoice;
  site: string;
}

/**
 * `plugin.inspect` params.
 */
export interface PluginInspectParams {
  /**
   * An absolute path to a `.bwx` package on this device.
   */
  path: string;
}

/**
 * `plugin.install` params.
 */
export interface PluginInstallParams {
  /**
   * `plugin.inspect`'s `packageHash`; a package that no longer has it is
   * refused.
   */
  packageHash: string;
  path: string;
}

/**
 * `plugin.uninstall` params.
 */
export interface PluginUninstallParams {
  id: string;
  /**
   * Keep the secrets it saved under `credentials`.
   */
  keepCredentials?: boolean;
}

/**
 * `plugin.enable` params.
 */
export interface PluginEnableParams {
  id: string;
}

/**
 * `plugin.disable` params.
 */
export interface PluginDisableParams {
  id: string;
}

/**
 * `plugin.grant` params.
 */
export interface PluginGrantParams {
  capability: CapabilityName;
  id: string;
}

/**
 * `plugin.revoke` params.
 */
export interface PluginRevokeParams {
  capability: CapabilityName;
  id: string;
}

/**
 * `plugin.logs` params.
 */
export interface PluginLogsParams {
  id: string;
}

/** Notifications pushed after `events.subscribe`, by name. */
export interface EngineEvents {
  "job.added": JobEvent;
  "job.updated": JobUpdatedEvent;
  "job.removed": JobRemovedEvent;
  "job.state": JobStateEvent;
  "job.progress": ProgressEvent;
  "queue.changed": QueueChangedEvent;
  "settings.changed": SettingsChangedEvent;
  "engine.limits": LimitsEvent;
  "plugin.changed": PluginChangedEvent;
  "events.resync": ResyncEvent;
}

/** One typed method per engine call. */
export class EngineApi {
  private readonly caller: RpcCaller;

  constructor(caller: RpcCaller) {
    this.caller = caller;
  }

  /**
   * Opens the session: checks the token, selects the API version, and lists the methods this connection's scope may call.
   */
  apiHello(params: ApiHelloParams): Promise<HelloResult> {
    return this.caller.call("api.hello", params) as Promise<HelloResult>;
  }

  /**
   * Engine version, job counts, and whether any job was ever added.
   */
  engineStatus(): Promise<EngineStatus> {
    return this.caller.call("engine.status") as Promise<EngineStatus>;
  }

  /**
   * Pauses every unfinished job.
   */
  enginePauseAll(): Promise<JobsResult> {
    return this.caller.call("engine.pauseAll") as Promise<JobsResult>;
  }

  /**
   * Queues again the jobs engine.pauseAll paused.
   */
  engineResumeAll(): Promise<JobsResult> {
    return this.caller.call("engine.resumeAll") as Promise<JobsResult>;
  }

  /**
   * Sets the engine's download limit, which applies to running jobs at once.
   */
  engineSetLimits(params: EngineSetLimitsParams = {}): Promise<EngineLimits> {
    return this.caller.call("engine.setLimits", params) as Promise<EngineLimits>;
  }

  /**
   * The engine's part of a diagnostics file: versions, uptime, counts, changed settings, plugins, and recent warnings; nothing of a job, no path, no secret.
   */
  engineDiagnostics(): Promise<DiagnosticsResult> {
    return this.caller.call("engine.diagnostics") as Promise<DiagnosticsResult>;
  }

  /**
   * Checkpoints every running job and stops the engine.
   */
  engineShutdown(): Promise<null> {
    return this.caller.call("engine.shutdown") as Promise<null>;
  }

  /**
   * One job, with the parts include asks for.
   */
  jobGet(params: JobGetParams): Promise<JobView> {
    return this.caller.call("job.get", params) as Promise<JobView>;
  }

  /**
   * The job's stored link, exactly as it was given.
   */
  jobInput(params: JobInputParams): Promise<InputResult> {
    return this.caller.call("job.input", params) as Promise<InputResult>;
  }

  /**
   * Jobs oldest first or in a sort, a page at a time.
   */
  jobList(params: JobListParams = {}): Promise<ListResult> {
    return this.caller.call("job.list", params) as Promise<ListResult>;
  }

  /**
   * How many jobs there are in all, in each state, queue, and category, as the sidebar counts them.
   */
  jobCounts(): Promise<CountsResult> {
    return this.caller.call("job.counts") as Promise<CountsResult>;
  }

  /**
   * Which inputs job.add would treat as duplicates of a job or of an earlier row.
   */
  jobCheckDuplicates(params: JobCheckDuplicatesParams): Promise<CheckDuplicatesResult> {
    return this.caller.call("job.checkDuplicates", params) as Promise<CheckDuplicatesResult>;
  }

  /**
   * What a download would be, without adding it.
   */
  jobProbe(params: JobProbeParams): Promise<ProbeResult> {
    return this.caller.call("job.probe", params) as Promise<ProbeResult>;
  }

  /**
   * What job.add would do to each row's name now; advice, as nothing is reserved.
   */
  jobPreviewNames(params: JobPreviewNamesParams): Promise<PreviewNamesResult> {
    return this.caller.call("job.previewNames", params) as Promise<PreviewNamesResult>;
  }

  /**
   * Adds one job per input; adds none if any input is refused.
   */
  jobAdd(params: JobAddParams): Promise<AddResult> {
    return this.caller.call("job.add", params) as Promise<AddResult>;
  }

  /**
   * Pauses jobs.
   */
  jobPause(params: JobPauseParams = {}): Promise<JobsResult> {
    return this.caller.call("job.pause", params) as Promise<JobsResult>;
  }

  /**
   * Queues paused jobs again.
   */
  jobResume(params: JobResumeParams = {}): Promise<JobsResult> {
    return this.caller.call("job.resume", params) as Promise<JobsResult>;
  }

  /**
   * Removes jobs, and their files if asked.
   */
  jobRemove(params: JobRemoveParams = {}): Promise<RemoveResult> {
    return this.caller.call("job.remove", params) as Promise<RemoveResult>;
  }

  /**
   * Brings back the jobs a job.remove took off the list, while its undo is open.
   */
  jobRestore(params: JobRestoreParams): Promise<RestoreResult> {
    return this.caller.call("job.restore", params) as Promise<RestoreResult>;
  }

  /**
   * Renames an unfinished job or moves it to another folder or queue.
   */
  jobUpdate(params: JobUpdateParams): Promise<JobView> {
    return this.caller.call("job.update", params) as Promise<JobView>;
  }

  /**
   * Queues failed jobs again.
   */
  jobRetry(params: JobRetryParams = {}): Promise<JobsResult> {
    return this.caller.call("job.retry", params) as Promise<JobsResult>;
  }

  /**
   * Gives a failed job a new link and queues it again. A link on another origin is refused while the job holds saved secrets, which go only to their own.
   */
  jobRefreshSource(params: JobRefreshSourceParams): Promise<JobView> {
    return this.caller.call("job.refreshSource", params) as Promise<JobView>;
  }

  /**
   * Removes jobs and erases what the engine kept of them.
   */
  jobForget(params: JobForgetParams = {}): Promise<RemoveResult> {
    return this.caller.call("job.forget", params) as Promise<RemoveResult>;
  }

  /**
   * Moves jobs to another queue or place in their queue; moves none if an id is unknown.
   */
  jobMove(params: JobMoveParams = {}): Promise<JobsResult> {
    return this.caller.call("job.move", params) as Promise<JobsResult>;
  }

  /**
   * The room on the volume a download would land on, and the volume's name.
   */
  fsFreeSpace(params: FsFreeSpaceParams = {}): Promise<FreeSpaceResult> {
    return this.caller.call("fs.freeSpace", params) as Promise<FreeSpaceResult>;
  }

  /**
   * Every queue, the default first, then in the user's order.
   */
  queueList(): Promise<QueueListResult> {
    return this.caller.call("queue.list") as Promise<QueueListResult>;
  }

  /**
   * Creates a queue.
   */
  queueCreate(params: QueueCreateParams): Promise<QueueView> {
    return this.caller.call("queue.create", params) as Promise<QueueView>;
  }

  /**
   * Renames a queue or changes its limit or folder.
   */
  queueUpdate(params: QueueUpdateParams): Promise<QueueView> {
    return this.caller.call("queue.update", params) as Promise<QueueView>;
  }

  /**
   * Removes a queue after moving its jobs to the default queue.
   */
  queueRemove(params: QueueRemoveParams): Promise<null> {
    return this.caller.call("queue.remove", params) as Promise<null>;
  }

  /**
   * Holds a queue and pauses its unfinished jobs.
   */
  queuePause(params: QueuePauseParams): Promise<QueueView> {
    return this.caller.call("queue.pause", params) as Promise<QueueView>;
  }

  /**
   * Releases a queue and queues again the jobs queue.pause paused.
   */
  queueResume(params: QueueResumeParams): Promise<QueueView> {
    return this.caller.call("queue.resume", params) as Promise<QueueView>;
  }

  /**
   * Moves a queue among the user queues; the default queue stays first.
   */
  queueMove(params: QueueMoveParams): Promise<QueueListResult> {
    return this.caller.call("queue.move", params) as Promise<QueueListResult>;
  }

  /**
   * Every engine setting in effect. A key without a default (`limits.download`, `proxy.manual.host`, `proxy.manual.port`, `proxy.manual.user`, `proxy.passwordRemoved`) is absent while it has no value, never `null`. `proxy.manual.passwordSaved` and `proxy.passwordRemoved` are read only.
   */
  settingsGet(): Promise<SettingsView> {
    return this.caller.call("settings.get") as Promise<SettingsView>;
  }

  /**
   * Changes the given settings; one invalid value changes none.
   */
  settingsPatch(params: SettingsPatchParams = {}): Promise<SettingsView> {
    return this.caller.call("settings.patch", params) as Promise<SettingsView>;
  }

  /**
   * Puts the given settings back to the defaults; with no keys, every setting but the categories and `welcome.version`.
   */
  settingsReset(params: SettingsResetParams = {}): Promise<SettingsView> {
    return this.caller.call("settings.reset", params) as Promise<SettingsView>;
  }

  /**
   * Saves the manual proxy's password in the credential store, in place of any saved, for the proxy in effect; never read back. A change of the proxy's type, host, port or user deletes it. Refused while `proxy.manual.user` is unset.
   */
  proxySetPassword(params: ProxySetPasswordParams): Promise<SettingsView> {
    return this.caller.call("proxy.setPassword", params) as Promise<SettingsView>;
  }

  /**
   * Deletes the manual proxy's saved password, if there is one.
   */
  proxyClearPassword(): Promise<SettingsView> {
    return this.caller.call("proxy.clearPassword") as Promise<SettingsView>;
  }

  /**
   * Which proxy applies to a URL, by the same rule downloads use: a manual proxy reports its type, host, port and saved password, a target that bypasses it or goes direct reports `direct`, and a manual proxy without a host or port, or with a user and no saved password, reports `unusable`.
   */
  proxyResolveFor(params: ProxyResolveForParams): Promise<ProxyRoute> {
    return this.caller.call("proxy.resolveFor", params) as Promise<ProxyRoute>;
  }

  /**
   * How many finished downloads a history.retention value would remove now; removes none.
   */
  historyCountExpired(params: HistoryCountExpiredParams): Promise<CountExpiredResult> {
    return this.caller.call("history.countExpired", params) as Promise<CountExpiredResult>;
  }

  /**
   * Starts pushing event notifications.
   */
  eventsSubscribe(params: EventsSubscribeParams = {}): Promise<SubscribeResult> {
    return this.caller.call("events.subscribe", params) as Promise<SubscribeResult>;
  }

  /**
   * Stops a subscription.
   */
  eventsUnsubscribe(params: EventsUnsubscribeParams): Promise<null> {
    return this.caller.call("events.unsubscribe", params) as Promise<null>;
  }

  /**
   * Records that a browser's extension connected to this engine.
   */
  captureConnect(params: CaptureConnectParams): Promise<null> {
    return this.caller.call("capture.connect", params) as Promise<null>;
  }

  /**
   * Every browser whose extension has connected to this engine.
   */
  captureListConnected(): Promise<ListConnectedResult> {
    return this.caller.call("capture.listConnected") as Promise<ListConnectedResult>;
  }

  /**
   * Captured jobs, newest first, as name, progress, and state.
   */
  captureListRecent(params: CaptureListRecentParams = {}): Promise<ListRecentResult> {
    return this.caller.call("capture.listRecent", params) as Promise<ListRecentResult>;
  }

  /**
   * The capture settings the extension reads: the size threshold, the site rules, and when the add dialog shows.
   */
  captureGetSettings(): Promise<CaptureSettings> {
    return this.caller.call("capture.getSettings") as Promise<CaptureSettings>;
  }

  /**
   * Sets one site's rule to always or never capture; `default` removes it.
   */
  captureSetSiteRule(params: CaptureSetSiteRuleParams): Promise<CaptureSettings> {
    return this.caller.call("capture.setSiteRule", params) as Promise<CaptureSettings>;
  }

  /**
   * Every installed plugin.
   */
  pluginList(): Promise<PluginListResult> {
    return this.caller.call("plugin.list") as Promise<PluginListResult>;
  }

  /**
   * Reads and checks a package file without installing it or running its code.
   */
  pluginInspect(params: PluginInspectParams): Promise<PluginInspectResult> {
    return this.caller.call("plugin.inspect", params) as Promise<PluginInspectResult>;
  }

  /**
   * Installs a package file if it still has the packageHash plugin.inspect gave, granting what it requires, and starts it.
   */
  pluginInstall(params: PluginInstallParams): Promise<PluginDone> {
    return this.caller.call("plugin.install", params) as Promise<PluginDone>;
  }

  /**
   * Removes a plugin with its package and its stored data.
   */
  pluginUninstall(params: PluginUninstallParams): Promise<PluginDone> {
    return this.caller.call("plugin.uninstall", params) as Promise<PluginDone>;
  }

  /**
   * Starts a plugin and keeps it on.
   */
  pluginEnable(params: PluginEnableParams): Promise<PluginDone> {
    return this.caller.call("plugin.enable", params) as Promise<PluginDone>;
  }

  /**
   * Stops a plugin and keeps it off.
   */
  pluginDisable(params: PluginDisableParams): Promise<PluginDone> {
    return this.caller.call("plugin.disable", params) as Promise<PluginDone>;
  }

  /**
   * Grants a capability the plugin's manifest asks for.
   */
  pluginGrant(params: PluginGrantParams): Promise<PluginDone> {
    return this.caller.call("plugin.grant", params) as Promise<PluginDone>;
  }

  /**
   * Takes back a capability; a running plugin restarts without it.
   */
  pluginRevoke(params: PluginRevokeParams): Promise<PluginDone> {
    return this.caller.call("plugin.revoke", params) as Promise<PluginDone>;
  }

  /**
   * A plugin's log since the engine started, and its counters.
   */
  pluginLogs(params: PluginLogsParams): Promise<PluginLogsResult> {
    return this.caller.call("plugin.logs", params) as Promise<PluginLogsResult>;
  }
}
