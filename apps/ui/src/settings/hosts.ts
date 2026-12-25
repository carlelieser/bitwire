// What the "Skip certificate checks for" list accepts before it asks to add
// a host. The engine checks every entry again and has the last word
// (ARCHITECTURE §12.3 "Insecure hosts").

import { createEffect, createSignal, on } from "solid-js";

import type { Problem } from "../engine/errors";
import type { SettingSource } from "../engine/rpc.gen";
import { message } from "../i18n";
import type { EngineSettingsStore } from "./engine";
import type { Checked } from "./values";

export const INSECURE_HOSTS = "tls.insecure_hosts";

/** The warning over the list, in the spec's words. */
export const RISK = "Downloads from these hosts aren't protected against tampering.";

/** Characters that make the text more than a host: a scheme, port, path, or user. */
const NOT_IN_A_HOST = /[:/?#@\s]/;
/** Letters (any script, for international names), digits, `.`, `-`, `_`; or an IPv6 address in brackets. */
const HOST = /^([\p{L}\p{N}_-]+(\.[\p{L}\p{N}_-]+)*|\[[0-9a-f:.]+\])$/u;

/** The host to add, lower-cased, or why the text is not one. */
export function hostEntry(text: string, listed: readonly string[]): Checked<string> {
  const host = text.trim().toLowerCase();
  if (host === "") {
    return { problem: "Enter a host name, such as nas.local." };
  }
  if (host.includes("*")) {
    return { problem: "Enter each host by its full name. Wildcards aren't allowed." };
  }
  if (!host.startsWith("[") && NOT_IN_A_HOST.test(host)) {
    return { problem: "Enter the host name alone, without https://, a port, or a path." };
  }
  if (!HOST.test(host)) {
    return { problem: "Enter a host name or IP address, such as nas.local or 192.168.1.20." };
  }
  if (listed.includes(host)) {
    return { problem: `${host} is already on the list.` };
  }
  return { value: host };
}

/** Linux checks no revocation, so there the body can't promise a withdrawn certificate is still refused. */
export function skipChecksBody(host: string, platform: string): string {
  return message(/linux/i.test(platform) ? "settings-skip-checks-body-linux" : "settings-skip-checks-body", { host });
}

/** Where a list that `config.toml` sets comes from, in words. */
export function fromFile(source: SettingSource | undefined): string | undefined {
  return source?.layer === "file" ? `Set in ${source.origin}.` : undefined;
}

/** The list in effect, what is typed, and the host waiting for confirmation. */
export function createHostEditor(engine: EngineSettingsStore) {
  const [text, setText] = createSignal("");
  const [problem, setProblem] = createSignal<Problem>();
  const [asking, setAsking] = createSignal<string>();
  const hosts = () => engine.view()?.[INSECURE_HOSTS] ?? [];
  const clear = () => (setText(""), setProblem(undefined));
  createEffect(on(engine.resets, clear, { defer: true }));
  const save = async (next: string[]) => {
    const refusal = await engine.patch({ [INSECURE_HOSTS]: next });
    setProblem(refusal);
    return refusal === undefined;
  };
  return {
    hosts,
    text,
    setText,
    problem,
    asking,
    isEditable: () => engine.isEditable(INSECURE_HOSTS),
    ask: () => {
      const checked = hostEntry(text(), hosts());
      setProblem("problem" in checked ? checked.problem : undefined);
      setAsking("value" in checked ? checked.value : undefined);
    },
    cancel: () => setAsking(undefined),
    /** Adds `host`; the refusal is the question's to show, so the row shows none. */
    add: async (host: string) => {
      const refusal = await engine.patch({ [INSECURE_HOSTS]: [...hosts(), host] });
      if (refusal === undefined) {
        clear();
      }
      return refusal;
    },
    remove: (host: string) => void save(hosts().filter((listed) => listed !== host)),
  };
}

export type HostEditor = ReturnType<typeof createHostEditor>;
