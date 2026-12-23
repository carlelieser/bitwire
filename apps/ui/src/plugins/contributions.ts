// The installed plugins and what each adds to the app, kept current from
// `plugin.changed` (PLUGINS §7.5). Every surface reads this one list. With a
// gateway that has no plugins it calls nothing and stays empty.

import { reasonOf } from "../engine/errors";
import type { Scheduler } from "../engine/scheduler";
import { createBackoff } from "../detail/retry";
import { checkDescription } from "./decode";
import { cleanPluginView, pluginReason } from "./pluginText";
import type { PluginGateway } from "./gateway";
import type { Description } from "./schema";
import type { PluginChangedEvent, PluginView } from "./wire";

/** A plugin and its checked description; `problem` says why a description was refused. */
export interface PluginEntry {
  plugin: PluginView;
  description?: Description;
  problem?: string;
}

export type ContributionsState =
  | { kind: "unavailable" }
  | { kind: "loading" }
  | { kind: "loaded"; entries: readonly PluginEntry[]; canSideload: boolean }
  | { kind: "failed"; reason: string };

/** Changes after which the list is read again. */
const LIST_CHANGES: ReadonlySet<string> = new Set(["installed", "uninstalled", "enabled", "disabled", "updated", "faulted"]);

/** Statuses in which the plugin runs: one awaiting approval of an update still runs its old version (PLUGINS §4). */
const RUNNING: ReadonlySet<PluginView["status"]> = new Set(["enabled", "updateNeedsApproval"]);

const hasContribution = (plugin: PluginView) => plugin.hasUi && RUNNING.has(plugin.status);

export class PluginContributions {
  private state: ContributionsState;
  private readonly listeners = new Set<() => void>();
  private readonly stops: (() => void)[] = [];
  private read = 0;
  private nextRetry = createBackoff();
  private retryTimer: (() => void) | undefined;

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
    this.retryTimer?.();
    this.stops.splice(0).forEach((stop) => stop());
  }

  /** Reads the list and every description again: after `refresh` effects and changes. */
  reload(): void {
    this.retryTimer?.();
    const mine = ++this.read;
    void this.readAll().then(
      (loaded) => mine === this.read && this.loaded(loaded),
      (error: unknown) => mine === this.read && this.failed(reasonOf(error)),
    );
  }

  private async readAll(): Promise<Extract<ContributionsState, { kind: "loaded" }>> {
    const list = await this.gateway.list();
    const entries = await Promise.all(list.plugins.map((plugin) => this.entryOf(cleanPluginView(plugin))));
    return { kind: "loaded", entries, canSideload: list.canSideload };
  }

  /** A description the plugin cannot give, or one that fails its check, turns its contribution off alone. */
  private async entryOf(plugin: PluginView): Promise<PluginEntry> {
    if (!hasContribution(plugin)) {
      return { plugin };
    }
    try {
      const checked = checkDescription((await this.gateway.ui(plugin.id)).document);
      return checked.isValid ? { plugin, description: checked.value } : { plugin, problem: checked.problem };
    } catch (error: unknown) {
      return { plugin, problem: pluginReason(error) };
    }
  }

  private loaded(state: ContributionsState): void {
    this.nextRetry = createBackoff();
    this.set(state);
  }

  /** A list that never loaded says why and tries again on the detail pane's backoff; a loaded one stays. */
  private failed(reason: string): void {
    if (this.state.kind !== "loaded") {
      this.set({ kind: "failed", reason });
    }
    this.retryTimer = this.scheduler.after(this.nextRetry(), () => this.reload());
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
