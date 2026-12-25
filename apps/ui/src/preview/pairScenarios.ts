import type { CategorySetting, SettingsView } from "../engine/rpc.gen";
import type { Scenario } from "./scenario";
import { sampleSettings } from "./settings";

const VIDEO: CategorySetting = { id: "my-video", name: "Video", extensions: ["mkv"] };

function leftOutTimeouts(): SettingsView {
  return { ...sampleSettings(), startWarnings: [{ kind: "settings_pair_refused", keys: ["connections.stall_after", "connections.read_timeout"] }] };
}

function setAsideVideo(): SettingsView {
  const settings = sampleSettings();
  const builtin = settings["categories.builtin"].filter((category) => category.name !== "Video");
  const sources = { ...settings.sources, "categories.user": { layer: "stored" as const } };
  return { ...settings, "categories.builtin": builtin, "categories.user": [VIDEO], sources, startWarnings: [{ kind: "builtin_category_set_aside", names: ["Video"] }] };
}

export function pairScenarios(base: Scenario) {
  return {
    "pair-left-out": {
      ...base,
      description: 'A start left out a stored stall time (20s) and silent server timeout (15s) that did not fit: Settings → Connections tops with the warning and both fields show what is in force. Entering a stall time under 15s, or a timeout over 20s, brings the saved pair into force and the warning goes; a stall time of 20s or more is refused with "This can\'t be more than Silent server timeout, which is 15s in your settings."',
      settings: leftOutTimeouts,
    },
    "category-set-aside": {
      ...base,
      description: "The person has a category named Video, like a built-in one: Settings → Categories tops with the warning, and the built-in Video is not in the list. (The fake keeps it out until the scenario is reloaded.)",
      settings: setAsideVideo,
    },
  } satisfies Record<string, Scenario>;
}
