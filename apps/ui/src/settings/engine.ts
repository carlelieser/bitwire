// The engine's settings in the settings window: read once connected, kept
// current from `settings.changed`, and changed one key at a time.

import { type Accessor, createEffect, createSignal, getOwner, on, onCleanup, runWithOwner } from "solid-js";

import { isOutcomeUnknown, isStale, reasonOf, unknownOutcome } from "../engine/errors";
import { lockedNote } from "../engine/locked";
import { limitRefusal } from "../limits/refusal";
import { allowedRefusal } from "./allowed";
import { folderRefusal, folderUnusable, isFolderRefusal } from "./folderRefusal";
import { retentionRefusal } from "./retention";
import { resetRefusal } from "./categories/restore";
import type { EngineApi, SettingSource, SettingsChangedEvent, SettingsPatchParams, SettingsView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";

export type SettingsKey = Exclude<keyof SettingsView, "sources" | "policy" | "startWarnings" | "defaultDirUnusable">;

/** Where a value fixed by the environment, a flag, or the managed policy comes from, in words; `undefined` when a change can still take effect. */
export function fixedBy(source: SettingSource | undefined): string | undefined {
  return source === undefined ? undefined : lockedNote(source.layer, source.origin);
}

/** Why the engine refused, or `undefined` when it did as asked. */
export type Outcome = Promise<string | undefined>;

/** A change the engine may or may not have made: P-122's words, which a row shows as a warning that names it (`Row`). */
const unknownChange = (error: unknown): string | undefined => (isOutcomeUnknown(error) ? unknownOutcome() : undefined);

/** A refusal in words other than the folder's. */
const otherRefusal = (error: unknown): string => unknownChange(error) ?? limitRefusal(error) ?? retentionRefusal(error) ?? allowedRefusal(error) ?? reasonOf(error);

/** A refused change in words, with the folder's wording when the change included the download folder. */
export function describeRefusal(error: unknown, changes: SettingsPatchParams): string {
  return ("storage.default_dir" in changes ? folderRefusal(error) : undefined) ?? otherRefusal(error);
}

/** A refused write of the welcome flow: only the folder's refusal, a plain `invalid_input` on a patch that holds the folder, is shown under the folder's field; every other refusal, with the engine's own reason, is for the alert. */
export function describeSetupRefusal(error: unknown, changes: SettingsPatchParams): { text: string; isFolder: boolean } {
  if ("storage.default_dir" in changes && isFolderRefusal(error)) {
    return { text: folderUnusable(), isFolder: true };
  }
  return { text: otherRefusal(error), isFolder: false };
}

export function createEngineSettings(api: EngineApi, transport: EngineTransport, isConnected: Accessor<boolean>) {
  const owner = getOwner();
  const [view, setView] = createSignal<SettingsView>();
  const [failure, setFailure] = createSignal<string>();
  const load = () => {
    api.settingsGet().then(
      (settings) => (setView(settings), setFailure(undefined)),
      (error: unknown) => isStale(error) || setFailure(reasonOf(error)),
    );
  };
  const receive = (notification: EngineNotification) => {
    if (notification.method === "settings.changed") {
      setView((notification.params as SettingsChangedEvent).settings);
    } else if (notification.method === "events.resync") {
      load();
    }
  };
  onCleanup(transport.listen(receive));
  createEffect(on(isConnected, (connected) => connected && load()));
  const [resets, setResets] = createSignal(0);
  const reset = async (keys?: SettingsKey[]): Outcome => {
    const error = await attempt(api.settingsReset(keys === undefined ? {} : { keys }));
    if (error === undefined) {
      setResets((count) => count + 1);
      return undefined;
    }
    return unknownChange(error) ?? resetRefusal(error, view()) ?? limitRefusal(error) ?? allowedRefusal(error) ?? reasonOf(error);
  };
  const attempt = async (call: Promise<SettingsView>): Promise<unknown> => {
    try {
      setView(await call);
      return undefined;
    } catch (error) {
      return error;
    }
  };
  const change = async (call: Promise<SettingsView>, changes: SettingsPatchParams): Outcome => {
    const error = await attempt(call);
    return error === undefined ? undefined : describeRefusal(error, changes);
  };
  const isReady = () => isConnected() && view() !== undefined;
  return {
    view,
    failure,
    /** Makes what a section keeps for the whole window: it is owned by this store, so it goes when the window does. */
    own: <Made>(make: () => Made): Made => {
      let made!: Made;
      runWithOwner(owner, () => {
        made = make();
      });
      return made;
    },
    /** Whether the settings can be changed now. */
    isReady,
    /** Why `key` cannot be changed, when a variable, a flag, or the policy sets it. */
    fixedBy: (key: SettingsKey) => fixedBy(view()?.sources?.[key]),
    /** Whether the managed policy locks `key`, which a reset by name is refused for too. */
    isPolicyLocked: (key: SettingsKey) => view()?.sources?.[key]?.layer === "policy",
    /** Whether `key` can be changed now. */
    isEditable: (key: SettingsKey) => isReady() && fixedBy(view()?.sources?.[key]) === undefined,
    patch: (changes: SettingsPatchParams) => change(api.settingsPatch(changes), changes),
    /** The refusal itself, for a section that words it from the engine's data; `undefined` when the engine did as asked. */
    tryPatch: (changes: SettingsPatchParams) => attempt(api.settingsPatch(changes)),
    /** Every setting but the category lists and `welcome.version` when no keys are given. */
    reset,
    /** Grows with each reset, so fields drop what was typed in them. */
    resets,
  };
}

export type EngineSettingsStore = ReturnType<typeof createEngineSettings>;
