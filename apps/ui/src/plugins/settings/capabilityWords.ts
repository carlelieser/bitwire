// A capability's row as the install review draws it: the sentence of
// `capabilitySentence`, with what the plugin declared in it (the purpose of
// its secrets, the programs it runs, the hosts it reaches) set as values of
// the sentence, each in a direction run of its own (PLUGINS §7.5, #632).

import { sentence, type Words } from "../../i18n";
import type { CapabilityView } from "../wire";
import { capabilitySentence } from "./sentences";

const list = (items: readonly string[]) => new Intl.ListFormat("en", { type: "conjunction" }).format(items);

function credentials(capability: CapabilityView): Words {
  const keys = list(capability.scope.keys ?? []);
  const purpose = capability.scope.purpose;
  return purpose === undefined ? sentence("plugins-cap-credentials", { keys }) : sentence("plugins-cap-credentials-purpose", { keys, purpose });
}

/** The row's words: plugin-declared parts are values; the rest is the app's sentence. */
export function capabilityWords(capability: CapabilityView): Words {
  switch (capability.name) {
    case "credentials":
      return credentials(capability);
    case "exec":
      return sentence("plugins-cap-exec", { programs: list(capability.scope.programs ?? []) });
    default:
      return capabilitySentence(capability);
  }
}
