// The palette's items, built from what the window can do right now
// (FEATURES §5 "Command palette").

import { actionLabel, type JobAction, type MenuEntry } from "../jobs/actions";
import { type ViewState, viewLabel } from "../jobs/format";
import { sectionsFor, type SectionId } from "../settings/catalog";
import type { ClientSettings } from "../settings/client";
import type { Counts } from "../sidebar/counts";
import { ALL, STATE_ORDER, type View } from "../sidebar/views";
import type { JobView } from "../engine/rpc.gen";
import { endSentence, reasonOf } from "../engine/errors";
import { message } from "../i18n";
import { formatRate } from "../limits/rate";
import type { Item, Sources } from "./model";

export const DOWNLOAD_MATCHES = 5;

export interface Actions {
  jobAction: (action: JobAction, ids: string[], queue?: string) => void;
  showJob: (id: string) => void;
  /** Shows the download, or says it was removed since the palette read it. */
  showDownload: (id: string, name: string) => Promise<void>;
  showView: (view: View) => void;
  openSettings: (section?: SectionId) => Promise<void>;
  add: (text: string) => void;
  /** Up to `limit` jobs the engine finds for `query`, newest first; a refusal rejects. */
  findDownloads: (query: string, limit: number) => Promise<JobView[]>;
  searchDownloads: (text: string) => void;
  pauseAll: () => Promise<void>;
  resumeAll: () => Promise<void>;
  patchSettings: (changes: Partial<ClientSettings>) => void;
  restartEngine: () => void;
  checkForUpdates: () => Promise<void>;
  setSpeedLimit: (bytesPerSecond: number | null) => Promise<void>;
}

export interface PaletteContext {
  /** The engine is away: its commands are left out. */
  isDimmed: boolean;
  isMac: boolean;
  selection: readonly (readonly MenuEntry[])[];
  queueNames: ReadonlyMap<string, string>;
  categoryNames: ReadonlyMap<string, string>;
  /** `null` until the list has loaded. */
  counts: Counts | null;
  settings: ClientSettings;
  /** The engine's limit, `undefined` until it is known, and its presets, slowest first. */
  speedLimit: { current: number | null | undefined; presets: readonly number[] };
  actions: Actions;
  pluginActions?: readonly Item[];
  hasPlugins?: boolean;
}

const ACTIVE_STATES: readonly ViewState[] = ["downloading", "queued", "waiting"];

const capitalized = (word: string) => word.charAt(0).toUpperCase() + word.slice(1);

function selectionItems(context: PaletteContext): Item[] {
  const { actions } = context;
  return context.selection.flat().flatMap((entry): Item[] => {
    if (entry.targets !== undefined) {
      return entry.targets.map((target) => ({
        id: `selection:${entry.action}:${target.id}`,
        group: "selection",
        label: `${actionLabel(entry.action)}: ${target.name}`,
        run: () => actions.jobAction(entry.action, target.ids, target.id),
      }));
    }
    return [{ id: `selection:${entry.action}`, group: "selection", label: actionLabel(entry.action), run: () => actions.jobAction(entry.action, entry.ids) }];
  });
}

const KIND_WORDS: Readonly<Record<View["kind"], string>> = { all: "view", state: "state", queue: "queue", category: "category" };

/** A label that two views share says what each is, so "Go to Work" is never offered twice. */
function toldApart(views: readonly { label: string; view: View }[]): string[] {
  const uses = new Map<string, number>();
  views.forEach(({ label }) => uses.set(label, (uses.get(label) ?? 0) + 1));
  return views.map(({ label, view }) => ((uses.get(label) ?? 0) > 1 ? `${label} — ${KIND_WORDS[view.kind]}` : label));
}

function viewItems(context: PaletteContext): Item[] {
  const { actions } = context;
  const views: { id: string; label: string; view: View }[] = [
    { id: "all", label: message("palette-all"), view: ALL },
    ...STATE_ORDER.map((state) => ({ id: state, label: viewLabel(state), view: { kind: "state", state } as View })),
    ...[...context.queueNames].map(([id, name]) => ({ id: `queue:${id}`, label: name, view: { kind: "queue", id } as View })),
    ...[...context.categoryNames].map(([id, name]) => ({ id: `category:${id}`, label: name, view: { kind: "category", id } as View })),
  ];
  const labels = toldApart(views);
  return views.map(({ id, label, view }, index) => ({ id: `go:${id}`, group: "go-to", label: message("palette-go-to", { label: labels[index] ?? label }), aliases: [label], run: () => actions.showView(view) }));
}

function settingsItems(context: PaletteContext): Item[] {
  const { actions } = context;
  const hint = context.isMac ? "⌘," : "Ctrl+,";
  const sections = sectionsFor(navigator.platform, context.hasPlugins === true).map(({ id, label }): Item => ({ id: `go:settings:${id}`, group: "go-to", label: message("palette-go-to-settings-section", { label }), aliases: [label], run: () => void actions.openSettings(id) }));
  return [{ id: "go:settings", group: "go-to", label: message("palette-go-to-settings"), hint, aliases: ["preferences"], run: () => void actions.openSettings() }, ...sections];
}

function pauseItems(context: PaletteContext): Item[] {
  const { counts, actions } = context;
  if (context.isDimmed || counts === null) {
    return [];
  }
  const hasActive = ACTIVE_STATES.some((state) => counts.states[state] > 0);
  return [
    ...(hasActive ? [{ id: "pause-all", group: "commands", label: message("palette-pause-all"), run: () => void actions.pauseAll() } satisfies Item] : []),
    ...(counts.states.paused > 0 ? [{ id: "resume-all", group: "commands", label: message("palette-resume-all"), run: () => void actions.resumeAll() } satisfies Item] : []),
  ];
}

function appearanceItems(context: PaletteContext): Item[] {
  const { settings, actions } = context;
  const themes = (["system", "light", "dark"] as const).filter((theme) => theme !== settings.theme);
  const densities = (["comfortable", "compact"] as const).filter((density) => density !== settings.density);
  return [
    ...themes.map((theme): Item => ({ id: `theme:${theme}`, group: "commands", label: message("palette-theme", { name: capitalized(theme) }), aliases: ["appearance"], run: () => actions.patchSettings({ theme }) })),
    ...densities.map((density): Item => ({ id: `density:${density}`, group: "commands", label: message("palette-density", { name: capitalized(density) }), aliases: ["height"], run: () => actions.patchSettings({ density }) })),
  ];
}

/** The id of the item that sets this limit, so the typed form and the listed one are one row. */
const limitId = (bytesPerSecond: number | null) => `limit:${bytesPerSecond ?? "off"}`;

function speedLimitItem(context: PaletteContext, bytesPerSecond: number | null): Item {
  const isNone = bytesPerSecond === null;
  return {
    id: limitId(bytesPerSecond),
    group: "commands",
    label: message("palette-set-speed-limit", { rate: formatRate(bytesPerSecond) }),
    aliases: isNone ? ["remove", "speed"] : ["speed"],
    run: () => void context.actions.setSpeedLimit(bytesPerSecond),
  };
}

function speedLimitItems(context: PaletteContext): Item[] {
  const { current, presets } = context.speedLimit;
  if (context.isDimmed || current === undefined) {
    return [];
  }
  return [null, ...presets].filter((rate) => rate !== current).map((rate) => speedLimitItem(context, rate));
}

function commandItems(context: PaletteContext): Item[] {
  const { actions } = context;
  return [
    { id: "add", group: "commands", label: message("palette-add-download"), hint: message(context.isMac ? "palette-add-key" : "palette-add-key-alt"), aliases: ["new", "link", "url"], run: () => actions.add("") },
    ...pauseItems(context),
    ...speedLimitItems(context),
    ...appearanceItems(context),
    { id: "restart-engine", group: "commands", label: message("palette-restart-engine"), run: actions.restartEngine },
    { id: "check-for-updates", group: "commands", label: message("palette-check-for-updates"), aliases: ["upgrade", "version"], run: () => void actions.checkForUpdates() },
  ];
}

const noteItem = (id: string, label: string): Item => ({ id: `downloads:${id}`, group: "downloads", label, isDisabled: true, run: () => undefined });


/** A failed read is a row in the group's place; `createDownloads` drops it when the text has moved on. */
async function downloadItems(context: PaletteContext, query: string): Promise<Item[]> {
  try {
    const jobs = await context.actions.findDownloads(query, DOWNLOAD_MATCHES);
    return jobs.map((job) => ({ id: `job:${job.id}`, group: "downloads", label: job.name, run: () => void context.actions.showDownload(job.id, job.name) }));
  } catch (error) {
    return [noteItem("failed", message("palette-search-failed", { reason: endSentence(reasonOf(error)) }))];
  }
}

/** The typed `limit 5` or `limit off`, which stands for the listed item of the same limit. */
function typedLimit(context: PaletteContext, bytesPerSecond: number | null): Item | undefined {
  if (context.isDimmed || context.speedLimit.current === undefined) {
    return undefined;
  }
  const label = bytesPerSecond === null ? message("palette-remove-speed-limit") : message("palette-set-speed-limit", { rate: formatRate(bytesPerSecond) });
  return { ...speedLimitItem(context, bytesPerSecond), group: "top", iconOf: "commands", label };
}

export function buildSources(context: PaletteContext): Sources {
  return {
    selection: selectionItems(context),
    goTo: [...viewItems(context), ...settingsItems(context)],
    commands: commandItems(context),
    pluginActions: context.isDimmed ? [] : (context.pluginActions ?? []),
    findDownloads: (query) => downloadItems(context, query),
    downloadsAway: context.isDimmed ? noteItem("away", message("palette-downloads-away")) : undefined,
    addLink: (url) => ({ id: "add-link", group: "top", label: message("palette-add", { url }), run: () => context.actions.add(url) }),
    speedLimit: (rate) => typedLimit(context, rate),
    searchDownloads: (query) => ({ id: "search-downloads", group: "top", iconOf: "downloads", isFallback: true, label: message("palette-search-downloads", { query }), run: () => context.actions.searchDownloads(query) }),
  };
}
