// What the person sees of the engine's folder trust (#565): a settings
// file others may read that the engine couldn't make private (P-139), and
// a file the engine left for its clients that the window refused while
// the engine runs (A-167).

import type { SettingsView } from "../engine/rpc.gen";
import type { Scenario } from "./scenario";
import { sampleSettings } from "./settings";

const DATA = "/Users/preview/Library/Application Support/Bitwire";

function notPrivate(reason?: string): () => SettingsView {
  return () => ({ ...sampleSettings(), startWarnings: [{ kind: "config_not_private", path: `${DATA}/config.toml`, ...(reason === undefined ? {} : { reason }) }] });
}

/** The scenarios built on `base`, a scenario with everything in it. */
export function folderTrustScenarios(base: Scenario) {
  return {
    "settings-config-not-private": {
      ...base,
      description: "The engine read config.toml though others may read it, as it couldn't make it private: Settings → General warns at its top, naming the file in full and the reason, with no action.",
      settings: notPrivate("Operation not permitted (os error 1)"),
    },
    "settings-config-not-private-no-reason": {
      ...base,
      description: "As settings-config-not-private, with no reason from the engine: the first sentence ends at \"private.\".",
      settings: notPrivate(),
    },
    "start-failed-client-file": {
      ...base,
      description: "The window refused rpc.token, a link, while the engine runs (exit 81 for a client file): Start failed names the data folder and the file by its role, with Restart engine, which replaces the file.",
      connection: {
        kind: "refused",
        cause: `Bitwire didn't start because it couldn't make its data folder, ${DATA}, private to your account: its rpc.token is refused: it is not a regular file.`,
      },
    },
  } satisfies Record<string, Scenario>;
}
