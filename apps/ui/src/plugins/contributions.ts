// The installed plugins and what each adds to the app, kept current from
// `plugin.changed` (PLUGINS §7.5). Every surface reads this one list. With a
// gateway that has no plugins it calls nothing and stays empty.

import { LinkError, reasonOf } from "../engine/errors";
import type { Scheduler } from "../engine/scheduler";
import { createBackoff } from "../detail/retry";
import { checkDescription } from "./decode";
import { cleanPluginView, pluginReason } from "./pluginText";
import type { PluginGateway } from "./gateway";
import type { Description } from "./schema";
import type { PluginChangedEvent, PluginListResult, PluginSettingsResult, PluginView } from "./wire";

/** A plugin, its checked description and saved settings; `problem` says why either could not be read, `isLoading` that they have not arrived. */
export interface PluginEntry {
  plugin: PluginView;
  description?: Description;
  /** As `plugin.getSettings` answered: what `settings.<id>` predicates read. */
  settings?: Readonly<Record<string, unknown>>;
  /** `url` fields whose saved user name and password the engine took out of `settings`. */
  userInfoRemoved?: readonly string[];
  problem?: string;
  isLoading?: boolean;
}

export type ContributionsState =
  | { kind: "unavailable" }
  | { kind: "loading" }
  | { kind: "loaded"; entries: readonly PluginEntry[]; canSideload: boolean }
  | { kind: "failed"; reason: string };

/** Changes after which the list is read again. */
const LIST_CHANGES: ReadonlySet<string> = new Set(["installed", "uninstalled", "enabled", "disabled", "updated", "faulted", "settings"]);

/** Statuses in which the plugin runs: one awaiting approval of an update still runs its old version (PLUGINS §4). */
export const RUNNING: ReadonlySet<PluginView["status"]> = new Set(["enabled", "updateNeedsApproval"]);

/** A description that fails its check turns its plugin's contribution off alone. */
function described(plugin: PluginView, document: unknown, saved: PluginSettingsResult): PluginEntry {
  const checked = checkDescription(document);
  return checked.isValid ? { plugin, description: checked.value, settings: saved.values, userInfoRemoved: saved.userInfoRemoved ?? [] } : { plugin, problem: checked.problem };
}

/** One read of the list, and the backoff of a description asked again after the link dropped. */
interface Asking {
  read: number;
  backoff: () => number;
}

export class PluginContributions {
  private state: ContributionsState;
  private readonly listeners = new Set<() => void>();
  private readonly stops: (() => void)[] = [];
  private read = 0;
  private nextRetry = createBackoff();
  private readonly timers = new Set<() => void>();

  constructor(
    private readonly gateway: PluginGateway,
    private readonly scheduler: Scheduler,
  ) {
    this.state = gateway.isAvailable ? { kind: "loading" } : { kind: "unavailable" };
  }

  get view(): ContributionsState {
    return this.state;
  }

  /** Every plugin's entry, or none while the list is not loaded. */
  get entries(): readonly PluginEntry[] {
    return this.state.kind === "loaded" ? this.state.entries : [];
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  /** Reads the list and follows changes; does nothing without plugins. */
  start(): void {
    if (!this.gateway.isAvailable) {
      return;
    }
    this.stops.push(this.gateway.listen((event) => this.changed(event)));
    this.reload();
  }

  stop(): void {
    this.read += 1;
    this.clearTimers();
    this.stops.splice(0).forEach((stop) => stop());
  }

  /** Reads the list, then each description on its own: after `refresh` effects and changes. */
  reload(): void {
    this.clearTimers();
    const mine = ++this.read;
    this.gateway.list().then(
      (list) => mine === this.read && this.listed(list, mine),
      (error: unknown) => mine === this.read && this.failed(reasonOf(error)),
    );
  }

  /** The list shows at once; each plugin's contribution follows when its own description arrives. */
  private listed(list: PluginListResult, read: number): void {
    this.nextRetry = createBackoff();
    const plugins = list.plugins.map(cleanPluginView);
    const hasContribution = (plugin: PluginView) => this.gateway.has("description") && plugin.hasUi && RUNNING.has(plugin.status);
    const entries = plugins.map((plugin) => (hasContribution(plugin) ? { plugin, isLoading: true } : { plugin }));
    this.set({ kind: "loaded", entries, canSideload: list.canSideload });
    plugins.filter(hasContribution).forEach((plugin) => this.describe(plugin, { read, backoff: createBackoff() }));
  }

  private describe(plugin: PluginView, asking: Asking): void {
    Promise.all([this.gateway.ui(plugin.id), this.gateway.getSettings(plugin.id)]).then(
      ([answer, saved]) => asking.read === this.read && this.replace(described(plugin, answer.document, saved)),
      (error: unknown) => asking.read === this.read && this.undescribed(plugin, error, asking),
    );
  }

  /** A dropped link is asked again on the backoff; a refusal of the description or the settings by the engine or the plugin turns that contribution off. */
  private undescribed(plugin: PluginView, error: unknown, asking: Asking): void {
    if (!(error instanceof LinkError)) {
      this.replace({ plugin, problem: pluginReason(error) });
      return;
    }
    this.later(asking.backoff(), () => this.describe(plugin, asking));
  }

  private replace(entry: PluginEntry): void {
    if (this.state.kind === "loaded") {
      this.set({ ...this.state, entries: this.state.entries.map((each) => (each.plugin.id === entry.plugin.id ? entry : each)) });
    }
  }

  /** A list that never loaded says why and tries again on the detail pane's backoff; a loaded one stays as it is (FEATURES §5). */
  private failed(reason: string): void {
    if (this.state.kind === "loaded") {
      return;
    }
    this.set({ kind: "failed", reason });
    this.later(this.nextRetry(), () => this.reload());
  }

  private later(ms: number, run: () => void): void {
    const cancel = this.scheduler.after(ms, () => {
      this.timers.delete(cancel);
      run();
    });
    this.timers.add(cancel);
  }

  private clearTimers(): void {
    this.timers.forEach((cancel) => cancel());
    this.timers.clear();
  }

  private changed(event: PluginChangedEvent): void {
    if (LIST_CHANGES.has(event.change)) {
      this.reload();
    }
  }

  private set(state: ContributionsState): void {
    this.state = state;
    this.listeners.forEach((listener) => listener());
  }
}
