// The situations the preview can show, chosen by `?scenario=` in the address.

import type { FailureReason } from "../engine/transport";
import type { LeftOver } from "../settings/leftOver";
import { categoryJobs, withFonts } from "./categoryJobs";
import { conflictJobs } from "./conflictJobs";
import { categoryFieldJobs, RETIRED } from "./categoryFieldJobs";
import { withCategorySettings, withLockedCategories, withLockedUserCategories, withUnmountedFolder } from "./categorySettings";
import { integrityJobs } from "./integrityJobs";
import type { ClockWatch } from "./fakeHistory";
import type { Listing } from "./fakeListing";
import { type SampleJobs, sampleJobs } from "./jobs";
import { logJobs } from "./logJobs";
import { longPathJobs, withDeepCategory } from "./longPathJobs";
import { manyJobs, manyLinks } from "./manyJobs";
import type { FailedReads } from "./failedReads";
import { duplicateScenarios } from "./duplicateScenarios";
import { rerunScenarios } from "./rerunScenarios";
import { retentionScenarios } from "./retentionScenarios";
import { pluginJobs } from "./pluginJobs";
import { FULL_PLUGIN_METHODS, MAIN_PLUGIN_METHODS } from "./pluginMethods";
import { signInJobs } from "./signInJobs";
import { BUSY_TICK_MS, busySearchJobs, filterSearchJobs, searchJobs } from "./searchJobs";
import { requestJobs, requestTabJobs } from "./requestJobs";
import type { UpdateStatus } from "../update/status";
import { sampleQueues } from "./queues";
import type { UndoPlan } from "./fakeUndo";
import {
  sampleSettings,
  withDownloadLimit,
  withCategoryFolders,
  withConflict,
  withInsecureHosts,
  withIdleExit,
  withLimits,
  withPolicy,
  withSidecarDiscovery,
} from "./settings";
import type { DesktopPlan } from "./fakeDesktop";
import { firstRunPolicyMarkSettings, firstRunPolicySettings, firstRunSettings } from "./welcomeSettings";
import type { QueueView, SettingsView } from "../engine/rpc.gen";

const GB = 1_000_000_000;

/** How the engine connection behaves. */
export type ConnectionPlan =
  | { kind: "up" }
  /** Goes away after `afterMs`; comes back on reconnect attempt `recoversOn` (1 is the first), or never. */
  | { kind: "drops"; afterMs: number; recoversOn?: number }
  | { kind: "refused"; cause: string; reason?: FailureReason };

export type SpacePlan = { kind: "free"; freeBytes: number } | { kind: "unreadable" };

export interface Scenario {
  description: string;
  jobs: (now: number) => SampleJobs;
  queues: () => QueueView[];
  settings: () => SettingsView;
  leftOver: LeftOver | null;
  space: SpacePlan;
  connection: ConnectionPlan;
  /** The engine has had a download before, even when none is left. */
  hasHadJobs: boolean;
  undo: UndoPlan;
  /** How often running downloads advance and report; the engine batches progress every 250 ms. */
  progressEveryMs: number;
  /** What a check for updates comes to. */
  updateResult: UpdateStatus;
  /** What the system lets Bitwire do with the clipboard and with notifications. */
  desktop: DesktopPlan;
  /** Categories the settings still list but the engine no longer knows, as after another window removed them: a job given one is refused. */
  retiredCategories?: readonly string[];
  /** The engine has plugins: the preview's fake ones (`pluginList.ts`); without, none, as the engine has today. */
  hasPlugins?: boolean;
  /** The plugin methods the engine lists in `api.hello` (`pluginMethods.ts`); main's when absent. */
  pluginMethods?: readonly string[];
  /** The settings window reaches the plugins through the engine's `plugin.*` methods and the real gateway, over the preview's plugins. */
  hasEnginePlugins?: boolean;
  /** What the add dialog starts with when the address gives no `text`. */
  addText?: () => string;
  /** How long the engine takes to answer a probe; at once when absent. */
  probeMs?: number;
  /** How much a command's answer lists; the engine's own when absent. */
  listing?: Listing;
  /** The engine watches a wall clock it does not believe yet, so what a count of days would remove is partly still to come. */
  clockWatch?: ClockWatch;
  /** The first this many reads of each thing the main window loads fail, as an engine that is not ready does. */
  failedReads?: FailedReads;
  /** How `job.checkDuplicates` goes wrong: refused (for the first `first` calls, or every call when absent), or as if the engine were away. */
  duplicateCheck?: { kind: "refused"; first?: number } | { kind: "away" };
}

const LEFT_OVER: LeftOver = { found: "/Users/preview/Library/Application Support/Bitwire/config.toml", readFrom: "/Users/preview/.config/bitwire/config.toml" };

const EVERYTHING: Scenario = {
  description: "Every state, queues, settings from each layer, a left-over config, plenty of room.",
  jobs: sampleJobs,
  queues: sampleQueues,
  settings: sampleSettings,
  leftOver: LEFT_OVER,
  space: { kind: "free", freeBytes: 200 * GB },
  connection: { kind: "up" },
  hasHadJobs: true,
  undo: "restores",
  progressEveryMs: 1_000,
  updateResult: { kind: "upToDate" },
  desktop: { clipboardAccess: "allowed", permission: "granted" },
};

/** The settings of the first scenario with the clipboard monitor on. */
const watching = () => ({ ...sampleSettings(), "clipboard.enabled": true });

/** The welcome flow over a data folder nobody has set up. */
const FIRST_RUN: Scenario = {
  ...EVERYTHING,
  description: "First run: the welcome flow over a data folder nobody has set up, every setting at its default. Step 2 refuses a folder with `missing` or `read-only` in its path, as the engine does for one that is not there or not writable. Finishing lands on All with its first-run empty state.",
  jobs: () => ({ jobs: [], retrying: [], held: [] }),
  settings: firstRunSettings,
  leftOver: null,
  hasHadJobs: false,
};

export const SCENARIOS = {
  all: EVERYTHING,
  empty: { ...EVERYTHING, description: "No downloads, and none ever added.", jobs: () => ({ jobs: [], retrying: [], held: [] }), leftOver: null, hasHadJobs: false },
  welcome: FIRST_RUN,
  "welcome-engine-stops": { ...FIRST_RUN, description: "First run, and the engine stops 3 s in and does not come back: the welcome flow stays, with the engine-stopped banner and Restart engine over it, until Start failed replaces it after about 7 s more.", connection: { kind: "drops", afterMs: 3_000 } },
  "welcome-policy": {
    ...EVERYTHING,
    description: "First run, and the managed policy fixes the download folder and sorting by category: step 2 shows both controls disabled with the policy's note.",
    jobs: () => ({ jobs: [], retrying: [], held: [] }),
    settings: firstRunPolicySettings,
    leftOver: null,
    hasHadJobs: false,
  },
  "welcome-fixed": {
    ...EVERYTHING,
    description: "First run, and the managed policy fixes the welcome mark at 0: the flow shows, and Done, Skip and Skip setup close it for the run without writing the mark, which the engine would refuse.",
    jobs: () => ({ jobs: [], retrying: [], held: [] }),
    settings: firstRunPolicyMarkSettings,
    leftOver: null,
    hasHadJobs: false,
  },
  categories: { ...EVERYTHING, description: "The sidebar's Categories group: every built-in category has downloads, in states of their own; the built-in Audio is renamed Sounds, and the person's Audio and Fonts have downloads too (`bitwirePreview.engine.settingsPatch({ \"categories.user\": [] })` removes them).", jobs: categoryJobs, settings: withFonts },
  integrity: {
    ...EVERYTHING,
    description: "Checksums in every state: unverified, verifying 63%, verified, mismatch, unsupported, weak, none; blocks that failed a Content-Digest; two downloads go on to verify. A digest ending in dead never matches.",
    jobs: integrityJobs,
  },
  "category-field": {
    ...EVERYTHING,
    description: "Sorting by category is on, with a category of your own (Anime, for mkv, in its own folder) and one the engine no longer knows (Retired, which a job.add refuses). Downloads sorted by the rules, one chosen by hand, and a finished one for the editor. In the add dialog a link with `by-type-pdf` or `by-type-video` in it reports that media type, which sorts a name without an extension.",
    jobs: categoryFieldJobs,
    settings: withCategoryFolders,
    retiredCategories: [RETIRED.id],
  },
  "long-paths": {
    ...EVERYTHING,
    description: "Sorting by category is on, and Deep archives, a category of your own for .deep files, has a folder past a job's bound: a .deep link adds to the download folder and says why, as the finished kept-backup.deep does in its detail pane. A folder that a file's name takes past the bound is `bitwirePreview.nearlyTooLong`; paste it into the add dialog's Folder field.",
    jobs: longPathJobs,
    settings: withDeepCategory,
  },
  "published-checksums": {
    ...EVERYTHING,
    description: "Checksum discovery is on: a link with `published` in it has a .sha256 file beside it, which the add dialog offers.",
    jobs: integrityJobs,
    settings: withSidecarDiscovery,
  },
  "request-options": { ...EVERYTHING, description: "Downloads with request options saved: all of them, headers only, a cookie only, none, one downloading, four with a sign-in (`options-signed-in`, `options-token-saved`, and two on an `http` link: `options-signed-in-http` with the sign-in allowed over it and `options-http` with none), and four whose keychain fails (`keychain-read-locked`, `-read-lost`, `-save-locked`, `-save-lost` in the name). The first has a 2.5 MB/s speed limit of its own and the downloading one 750 KB/s. A link with `needs-cookie` answers 403 until a cookie is given, one with `needs-sign-in` answers 401 until a sign-in is given, one with `limit-capped` refuses an own speed limit above 2 MB/s, one with `keychain-locked` or `keychain-unreadable` is refused as an add with a locked or an unreadable-key keychain is.", jobs: requestJobs },
  request: { ...EVERYTHING, description: "The Request tab, with these downloads: `options-all-saved` (every option saved), `options-headers-only`, `options-cookie-only`, `options-none`, `options-while-downloading`, `options-signed-in` and `options-token-saved` (a saved sign-in of each kind), `options-signed-in-http` and `options-http` (an `http` link, with a sign-in allowed over it or none), `options-finished` (a referrer, no **Edit…**), `options-slow-read` (every read takes 4 s: the loading line), `options-keychain-read-locked` and `options-keychain-read-lost` (reading the options fails and stays failed), `options-keychain-read-recovers` (a locked keychain: four reads fail, the fifth, **Retry** after the automatic ones, answers), and `options-keychain-save-locked` and `options-keychain-save-lost` (their reads answer; saving in the editor fails).", jobs: requestTabJobs },
  "sign-in": { ...EVERYTHING, description: "Downloads a server asked a sign-in of, each way the engine reports it: a user name and password (Digest and Basic offered, or Bearer and Basic), a token (Bearer alone), refused once already, asked by another site than the link's (nothing offered), over an http link, over an http link the same host asks of over https, with nothing Bitwire answers, with realms that are markup, imitate the sheet's words, look like a site, or have joiners that join Persian and Devanagari letters, an emoji sequence, and a Latin pair beside the flag of Scotland, one the job's credentials may not go to, and a proxy's. A password or token of `wrong` is refused again after the retry; any other is taken.", jobs: signInJobs },
  log: { ...EVERYTHING, description: "Logs on the Log tab: every entry kind, 500 entries over three days, evicted earlier entries, an empty log, and one gaining an entry a second.", jobs: logJobs },
  search: { ...EVERYTHING, description: "Search: 1,200 quarterly reports (a search for \"report\" reads two pages), 6,000 archives (a search for \"archive\" reads six pages, each taking 0.7 s, so the pages are seen arriving) and three running downloads, names with accents, `ß`, strokes, a host written in Unicode (`bücher`), and Chinese, Japanese, and Thai text; a search for \"slow\" answers after 4 s; a query of 17 words or 1,025 bytes is refused. `bitwirePreview.engine.queryReads` lists the reads.", jobs: searchJobs },
  "search-busy": { ...EVERYTHING, description: "The search scenario with an engine that is never quiet: four downloads change between running and paused ten times a second, so job.state events keep coming. A search reads nothing for them (see `bitwirePreview.engine.queryReads`).", jobs: busySearchJobs, progressEveryMs: BUSY_TICK_MS },
  "search-filter": { ...EVERYTHING, description: "The Filter popover over the busy search scenario: four downloads flip between running and paused ten times a second, so a state filter lists and drops them at each flip and the engine is never read for a filter (see `bitwirePreview.engine.queryReads`), and three running downloads have no known size, which a size filter leaves out. Queued reports are in the Work queue.", jobs: filterSearchJobs, progressEveryMs: BUSY_TICK_MS },
  "search-reconnects": { ...EVERYTHING, description: "The search scenario, with the engine going away after 10 s and answering the first reconnect.", jobs: searchJobs, connection: { kind: "drops", afterMs: 10_000, recoversOn: 1 } },
  "empty-cleared": { ...EVERYTHING, description: "No downloads left after a cleared history.", jobs: () => ({ jobs: [], retrying: [], held: [] }), leftOver: null },
  "log-reconnects": { ...EVERYTHING, description: "The log scenario, with the engine going away after 10 s and answering the first reconnect.", jobs: logJobs, connection: { kind: "drops", afterMs: 10_000, recoversOn: 1 } },
  "low-space": { ...EVERYTHING, description: "2 GB free: the add dialog warns for 4.7 GB (a link with `big`).", space: { kind: "free", freeBytes: 2 * GB } },
  "space-unreadable": { ...EVERYTHING, description: "The engine cannot read the volume's free space.", space: { kind: "unreadable" } },
  "undo-files-gone": { ...EVERYTHING, description: "Undo brings rows back, but the Trash was emptied of their files.", undo: "filesGone" },
  "undo-expired": { ...EVERYTHING, description: "Undo comes too late: the engine has made the removal final.", undo: "expired" },
  "data-kept": { ...EVERYTHING, description: "The disk refuses every file and part a removal would move or delete: Remove to the Trash and Cancel say the data stayed in their folders, and **Undo** brings the downloads back.", undo: "dataKept" },
  "many-links": { ...EVERYTHING, description: "The add dialog starts with 10,000 links, each probed in 5 ms, two at a time as the dialog sends them: for the list's window, its keys, and its long tasks.", addText: manyLinks, probeMs: 5 },
  "many-jobs": { ...EVERYTHING, description: "10,000 downloads, 100 of them running and reporting progress every 250 ms: for measuring scrolling (`bitwirePreview.measureScroll`).", jobs: manyJobs, progressEveryMs: 250 },
  "engine-stops": { ...EVERYTHING, description: "The engine goes away after 3 s and never comes back.", connection: { kind: "drops", afterMs: 3_000 } },
  "engine-reconnects": { ...EVERYTHING, description: "The engine goes away after 3 s and answers the second reconnect.", connection: { kind: "drops", afterMs: 3_000, recoversOn: 2 } },
  "counts-retry": { ...EVERYTHING, description: "The first three reads of the sidebar's counts fail: the numbers are missing, then arrive at the third retry, 7 s in (retries at 1, 2 and 4 s).", failedReads: { counts: 3 } },
  "load-retry": { ...EVERYTHING, description: "The first reads of what the list loads fail: the downloads once, the queues and the categories twice, the download history three times, the counts four times. The banner names one failure at a time, and each goes when a read of what it names answers (retries at 1, 2 and 4 s).", failedReads: { downloads: 1, queues: 2, categories: 2, history: 3, counts: 4 } },
  "start-failed": { ...EVERYTHING, description: "The engine does not start.", connection: { kind: "refused", cause: "Another engine holds the data folder." } },
  "connection-refused": {
    ...EVERYTHING,
    description: "The engine refuses the shell's token, as the shell words it.",
    connection: { kind: "refused", cause: "The engine refused the connection: invalid token." },
  },
  "insecure-hosts-none": {
    ...EVERYTHING,
    description: "No host skips certificate checks.",
    settings: withInsecureHosts([], { layer: "default" }),
  },
  "insecure-hosts-file": {
    ...EVERYTHING,
    description: "config.toml lists the hosts that skip certificate checks.",
    settings: withInsecureHosts(["build.internal", "nas.local"], { layer: "file", origin: "/Users/preview/.config/bitwire/config.toml" }),
  },
  "insecure-hosts-variable": {
    ...EVERYTHING,
    description: "A variable lists the hosts that skip certificate checks, so the window cannot change them.",
    settings: withInsecureHosts(["10.0.0.2", "nas.local"], { layer: "environment", origin: "BITWIRE_TLS_INSECURE_HOSTS" }),
  },
  "category-settings": {
    ...EVERYTHING,
    description: "The Settings window's Categories section: Audio renamed Sounds, the person's Fonts and Audio (with downloads in them) and Anime (with a folder of its own), and sorting by category on. A folder with `missing` or `read-only` in its path is refused, as the engine refuses it.",
    jobs: categoryJobs,
    settings: withCategorySettings,
  },
  "category-settings-locked": {
    ...EVERYTHING,
    description: "The Categories section with the built-in list fixed by a variable, the person's by the managed policy, and sorting by category by a flag.",
    jobs: categoryJobs,
    settings: withLockedCategories,
  },
  "category-settings-user-locked": {
    ...EVERYTHING,
    description: "The Categories section with the person's list fixed by the managed policy, and a built-in category renamed so that restoring the built-in list would repeat the name of the person's Audio.",
    jobs: categoryJobs,
    settings: withLockedUserCategories,
  },
  "category-settings-unmounted": {
    ...EVERYTHING,
    description: "The Categories section with Anime's folder on a drive that is not mounted: the engine refuses every change to the person's list and names Anime, which is invisible behind another category's open sheet unless the sheet says so.",
    jobs: categoryJobs,
    settings: withUnmountedFolder,
  },
  "policy-locked": {
    ...EVERYTHING,
    description: "The managed policy locks the connections per download, the file-conflict policy (Fail), update checks, the update channel, the download folder, the insecure hosts, the speed limits, stopping the engine when idle (Never), and how long history is kept (90 days); the window cannot change them.",
    settings: withPolicy,
  },
  "file-conflicts": {
    ...EVERYTHING,
    description: "Jobs a name clash stopped, one for each way: `report.pdf` (skipped), `budget.xlsx` (stopped by Fail), `appeared-while-fetching.zip` (a file that has gone since, so Retry runs it), and `folder-in-the-way.zip` (a folder, which Retry cannot free); the finished `report.pdf` and `budget.xlsx` still hold their names, so Retry fails them again until one is renamed; `photo.png`, whose file another download replaced; and `annual-report.pdf`, running with Overwrite, whose Detail pane says it replaces a file. The setting is Skip, so an add dialog row named `report.pdf` is left out and Overwrite replaces it",
    jobs: conflictJobs,
    settings: withConflict("skip", { layer: "stored" }),
  },
  "conflict-setting-stored": {
    ...EVERYTHING,
    description: "Settings → Downloads: **When a file already exists** is Overwrite, set in the window.",
    settings: withConflict("overwrite", { layer: "stored" }),
  },
  "conflict-setting-variable": {
    ...EVERYTHING,
    description: "Settings → Downloads: **When a file already exists** is Skip, set by a variable, so the window cannot change it.",
    settings: withConflict("skip", { layer: "environment", origin: "BITWIRE_STORAGE_CONFLICT" }),
  },
  "conflict-setting-overwrite-variable": {
    ...EVERYTHING,
    description: "Settings → Downloads: **When a file already exists** is Overwrite, set by a variable, so the window cannot change it and shows the note without asking.",
    settings: withConflict("overwrite", { layer: "environment", origin: "BITWIRE_STORAGE_CONFLICT" }),
  },
  "idle-exit-file": {
    ...EVERYTHING,
    description: "config.toml stops the engine after 2 hours idle, a time Settings → Advanced does not offer, so it shows first in the list.",
    settings: withIdleExit("2h", { layer: "file", origin: "/Users/preview/.config/bitwire/config.toml" }),
  },
  "limits-stored": {
    ...EVERYTHING,
    description: "A download limit of 2.5 MB/s and the most presets the engine keeps, 8, so adding one is refused.",
    settings: withLimits("2500KB", ["1MB", "2MB", "5MB", "10MB", "20MB", "50MB", "100MB", "200MB"], { layer: "stored" }),
  },
  "limits-file": {
    ...EVERYTHING,
    description: "config.toml sets the download limit and the presets.",
    settings: withLimits("10MB", ["1MB", "5MB", "10MB"], { layer: "file", origin: "/Users/preview/.config/bitwire/config.toml" }),
  },
  "limits-variable": {
    ...EVERYTHING,
    description: "Variables set the download limit and the presets, so the window cannot change them.",
    settings: withLimits("5MB", ["500KB", "5MB"], { layer: "environment", origin: "BITWIRE_LIMITS_DOWNLOAD" }),
  },
  ...duplicateScenarios(EVERYTHING),
  ...rerunScenarios(EVERYTHING),
  ...retentionScenarios(EVERYTHING),
  "start-failed-newer": {
    ...EVERYTHING,
    description: "The data is newer than this version; checking for updates finds one.",
    connection: { kind: "refused", cause: "This version is older than your data. Update Bitwire.", reason: "newerData" },
    updateResult: { kind: "ready", version: "0.2.0" },
  },
  "start-failed-config": {
    ...EVERYTHING,
    description: "The engine refuses an invalid config.toml.",
    connection: { kind: "refused", cause: "config.toml line 4: unknown key.", reason: "invalidConfiguration" },
  },
  "start-failed-policy": {
    ...EVERYTHING,
    description: "The organization's managed policy cannot be applied, so the engine does not start: the cause points to an administrator and only Restart engine is offered.",
    connection: {
      kind: "refused",
      cause: "Your organization's policy for Bitwire can't be applied: /etc/bitwire/policy.toml: connections.per_job must be 1 to 32. Contact your administrator.",
      reason: "invalidPolicy",
    },
  },
  "start-failed-foreign-link": {
    ...EVERYTHING,
    description: "A link on the way to the data folder belongs to another user, so the engine does not start (exit 80): the cause names the data folder and the link, both in full, and Restart engine is offered as for any start that failed (P-134).",
    connection: {
      kind: "refused",
      cause:
        "Bitwire can't use its data folder, /Users/preview/Library/Application Support/Bitwire, because /Users/preview/Library, on the way to it, is a link another user of this computer controls. Choose a folder inside your home folder, or have that link removed.",
    },
  },
  "limit-custom": { ...EVERYTHING, description: "The engine's download limit is 3 MB/s, which is no preset: the status bar says so, and the custom value starts from it.", settings: withDownloadLimit("3MB", { layer: "stored" }) },
  "limit-fixed": {
    ...EVERYTHING,
    description: "A variable fixes the download limit at 2 MB/s, so the engine refuses every change.",
    settings: withDownloadLimit("2MB", { layer: "environment", origin: "BITWIRE_LIMITS_DOWNLOAD" }),
  },
  "limit-policy": {
    ...EVERYTHING,
    description: "The managed policy fixes the download limit at 2 MB/s, so the engine refuses every change from the status bar, the tray's Custom… window, the palette, and Settings, and each says the organization's policy sets it.",
    settings: withDownloadLimit("2MB", { layer: "policy", origin: "/etc/bitwire/policy.toml" }),
  },
  "clipboard-on": { ...EVERYTHING, description: "The clipboard monitor is on; copy with bitwirePreview.desktop.copy(text), leave the window with setAttended(false), see bitwirePreview.desktop.shown.", settings: watching },
  "clipboard-unreadable": { ...EVERYTHING, description: "The monitor is on and the shell can't ask the system about the clipboard.", settings: watching, desktop: { clipboardAccess: "unreadable", permission: "granted" } },
  "clipboard-blocked": { ...EVERYTHING, description: "The monitor is on and macOS blocks Bitwire from reading the clipboard.", settings: watching, desktop: { clipboardAccess: "blocked", permission: "granted" } },
  "clipboard-focused-only": { ...EVERYTHING, description: "The monitor is on and the desktop shows the clipboard to a focused window only.", settings: watching, desktop: { clipboardAccess: "focused-only", permission: "granted" } },
  "notifications-denied": { ...EVERYTHING, description: "The system has notifications turned off for Bitwire.", desktop: { clipboardAccess: "allowed", permission: "denied" } },
  "notifications-unknown": { ...EVERYTHING, description: "The system has not asked about notifications yet.", desktop: { clipboardAccess: "allowed", permission: "unknown" } },
  "notifications-unreported": { ...EVERYTHING, description: "The system does not say whether Bitwire may notify, as on Linux.", desktop: { clipboardAccess: "allowed", permission: "unreported" } },
  "notifications-screen-only": { ...EVERYTHING, description: "Bitwire runs as administrator on Windows, so notifications are answered only on the screen.", desktop: { clipboardAccess: "allowed", permission: "screenOnly" } },
  "notifications-unreadable": { ...EVERYTHING, description: "The shell can't ask the system about notifications.", desktop: { clipboardAccess: "allowed", permission: "unreadable" } },
  plugins: {
    ...EVERYTHING,
    description:
      "Plugins: GitHub Releases (settings in groups, an option source whose first answer fails, a sign-in that finishes after 3 s, columns, a Release panel, actions with every effect, one opening a javascript: link the client refuses), ntfy (every other field type; its test button fails once; a topic of `taken` is refused; an update waits), Mirror Finder (asks a question of `paused-needs-input.bin`; its saved settings are an older version's: a region no longer offered, and a relay whose user name and password the engine took out), Media Info (turned off, which pauses `paused-downloader-off.bin`), a plugin whose text is markup, one whose description is refused, a faulted one with an update that adds a high-risk permission (Update to 0.5.0… opens its approval), and a blocked one. Install from file… offers in turn a package from a verified publisher, an unsigned one, and one with high-risk permissions under a hostile name; each opens the install review, and a link a plugin opens asks first, naming its host. In the add dialog a `/releases/` link shows GitHub Releases' fields (its assets follow the platform and the link's version) and, unless its category is Documents, its signature check, with ntfy's summary once for each call's rows; a `release-updated` link is refused for Linux; `mediainfo` names Media Info, which the engine turned on after the list was read, so the row says it is off; `hostile` names the markup plugin; `refused-panel` names the one whose description is refused.",
    jobs: pluginJobs,
    hasPlugins: true,
  },
  "plugins-engine": {
    ...EVERYTHING,
    description:
      "Settings → Plugins through the engine's `plugin.*` methods and the real gateway, over the preview's plugins, with the engine listing every plugin method: each plugin's page has Settings, Permissions, Activity, and About, **Run now** on its task, and **Update** where one is on offer.",
    hasEnginePlugins: true,
    pluginMethods: FULL_PLUGIN_METHODS,
  },
  "plugins-engine-main": {
    ...EVERYTHING,
    description:
      "As `plugins-engine`, with the engine listing the plugin methods main has: the list, switches, Permissions, Activity, **Install from file…**, and **Uninstall…** work; there is no Settings tab, no **Update**, and no **Run now**.",
    hasEnginePlugins: true,
    pluginMethods: MAIN_PLUGIN_METHODS,
  },
  "plugins-engine-readonly": {
    ...EVERYTHING,
    description:
      "As `plugins-engine-main`, with the engine listing neither `plugin.grant` nor `plugin.revoke`: a plugin's Permissions tab shows each permission's state with no buttons, and says the engine can't change them.",
    hasEnginePlugins: true,
    pluginMethods: MAIN_PLUGIN_METHODS.filter((method) => method !== "plugin.grant" && method !== "plugin.revoke"),
  },
} satisfies Record<string, Scenario>;

export type ScenarioName = keyof typeof SCENARIOS;

export const SCENARIO_NAMES = Object.keys(SCENARIOS) as ScenarioName[];
