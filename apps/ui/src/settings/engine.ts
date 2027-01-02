import { type Accessor, createEffect, createSignal, getOwner, on, onCleanup, runWithOwner } from "solid-js";

import { fullReason } from "../engine/dataFolder";
import { endSentence, engineData, isStale, LinkError, reasonOf, type Refusal, refusalOf, withoutStop } from "../engine/errors";
import { lockedNote } from "../engine/locked";
import { message, plain, sentence, type Words } from "../i18n";
import { limitRefusal } from "../limits/refusal";
import { allowedRefusal } from "./allowed";
import { folderRefusal, folderWords, isFolderRefusal, reasonWithoutKey } from "./folderRefusal";
import { pairRefusal } from "./pairs";
import { retentionRefusal } from "./retention";
import { refusedKey, settingLabel } from "./settingKeys";
import { resetRefusal } from "./categories/restore";
import type { EngineApi, SettingSource, SettingsChangedEvent, SettingsPatchParams, SettingsView } from "../engine/rpc.gen";
import type { EngineNotification, EngineTransport } from "../engine/transport";

export type SettingsKey = Exclude<
  keyof SettingsView,
  "sources" | "policy" | "startWarnings" | "defaultDirUnusable" | "proxy.manual.passwordSaved" | "proxy.passwordRemoved"
>;

export function fixedBy(source: SettingSource | undefined): string | undefined {
  return source === undefined ? undefined : lockedNote(source.layer, source.origin);
}

export type Outcome = Promise<Refusal | undefined>;

const fieldRefusal = (error: unknown, changes: SettingsPatchParams): Words | undefined =>
  limitRefusal(error) ?? retentionRefusal(error) ?? allowedRefusal(error) ?? pairRefusal(error, changes) ?? folderWords(error);

/** Names the setting by its row's label, never its key. */
function saveRefused(error: unknown, changes: SettingsPatchParams): Words {
  const isLink = error instanceof LinkError;
  if (engineData(error) === undefined && !isLink) {
    return reasonOf(error);
  }
  const reason = isLink ? withoutStop(reasonOf(error)) : reasonWithoutKey(error);
  const key = refusedKey(error, changes, reasonOf(error));
  const setting = key === undefined ? undefined : settingLabel(key);
  if (setting !== undefined) {
    return sentence("settings-save-refused", { setting, reason });
  }
  return isLink ? endSentence(reason) : sentence("settings-save-refused-unlabelled", { reason });
}

function fullRefused(error: unknown, changes: SettingsPatchParams): string | undefined {
  const reason = fullReason(error);
  if (reason === undefined) {
    return undefined;
  }
  const key = refusedKey(error, changes, reasonOf(error));
  const setting = key === undefined ? undefined : settingLabel(key);
  const opening = reason.charAt(0).toLocaleUpperCase() + reason.slice(1);
  return setting === undefined ? message("engine-full-refused", { reason: opening }) : message("settings-save-full", { setting, reason });
}

export function describeRefusal(error: unknown, changes: SettingsPatchParams): Words {
  const folder = "storage.default_dir" in changes ? folderRefusal(error) : undefined;
  return fullRefused(error, changes) ?? folder ?? fieldRefusal(error, changes) ?? saveRefused(error, changes);
}

/** Only the folder's refusal is shown under the folder's field; every other refusal is for the alert. */
export function describeSetupRefusal(error: unknown, changes: SettingsPatchParams): { text: string; isFolder: boolean; setting?: string } {
  const folder = "storage.default_dir" in changes && isFolderRefusal(error) ? folderWords(error) : undefined;
  if (folder !== undefined) {
    return { text: plain(folder), isFolder: true };
  }
  const isEngine = engineData(error) !== undefined;
  const field = fieldRefusal(error, changes);
  const data = engineData(error);
  const named = [data?.path, data?.field].find((name) => name !== undefined && settingLabel(name) !== undefined);
  return { text: field === undefined ? (isEngine ? reasonWithoutKey(error) : reasonOf(error)) : plain(field), isFolder: false, setting: named === undefined ? undefined : settingLabel(named) };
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
    return refusalOf(error, resetRefusal(error, view()) ?? limitRefusal(error) ?? allowedRefusal(error) ?? saveRefused(error, {}));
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
    return error === undefined ? undefined : refusalOf(error, describeRefusal(error, changes));
  };
  const isReady = () => isConnected() && view() !== undefined;
  return {
    view,
    failure,
    /** What `make` builds is owned by this store, so it goes when the window does. */
    own: <Made>(make: () => Made): Made => {
      let made!: Made;
      runWithOwner(owner, () => {
        made = make();
      });
      return made;
    },
    isReady,
    fixedBy: (key: SettingsKey) => fixedBy(view()?.sources?.[key]),
    /** The engine refuses a reset by name of a policy-locked key too. */
    isPolicyLocked: (key: SettingsKey) => view()?.sources?.[key]?.layer === "policy",
    isEditable: (key: SettingsKey) => isReady() && fixedBy(view()?.sources?.[key]) === undefined,
    patch: (changes: SettingsPatchParams) => change(api.settingsPatch(changes), changes),
    /** The raw refusal, for a section that words it from the engine's data. */
    tryPatch: (changes: SettingsPatchParams) => attempt(api.settingsPatch(changes)),
    /** With no keys, every setting but the category lists and `welcome.version`. */
    reset,
    /** Grows with each reset so fields drop what was typed in them. */
    resets,
  };
}

export type EngineSettingsStore = ReturnType<typeof createEngineSettings>;
