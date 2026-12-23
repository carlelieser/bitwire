// The effects an action returned (PLUGINS §7.4), read from `plugin.invoke`'s
// answer into what the client will do, in order. An effect of a kind this
// client does not know is left out; one it will not perform is kept as a
// refusal, so the person is told.

import { checkForm } from "./decode";
import { isString, JsonReader, Malformed } from "./json";
import type { FormDocument } from "./schema";
import { shownText } from "./text";
import type { Tone } from "./wire";

/** The most effects one answer may carry; the rest are left out. */
export const MAX_EFFECTS = 16;

/** Schemes `openUrl` opens (PLUGINS §7.4, ARCHITECTURE §13). */
export const OPENED_SCHEMES: readonly string[] = ["http", "https"];

/** The most characters `copyText` copies. */
export const MAX_COPIED_CHARS = 64 * 1024;

export type Effect =
  | { kind: "showToast"; tone: Tone; message: string }
  | { kind: "copyText"; text: string }
  | { kind: "openUrl"; url: string }
  | { kind: "revealJob"; jobId: string }
  | { kind: "showForm"; form: FormDocument }
  | { kind: "beginSignIn"; signInId: string; url: string }
  | { kind: "refresh" }
  | { kind: "refused"; what: "openUrl" | "showForm" | "copyText" | "beginSignIn" };

const TONES: readonly Tone[] = ["info", "success", "warning", "error"];

/** The longest address the client opens, as the shell's `open_web_link` (PLUGINS §7.5). */
export const MAX_LINK_BYTES = 8 * 1024;

/**
 * Whether the address is one the client opens: absolute, `http` or
 * `https`, with a host, and without a user name or password, which would
 * make `https://github.com@evil.com/` read as GitHub.
 */
export function isOpenable(url: string): boolean {
  if (new TextEncoder().encode(url).length > MAX_LINK_BYTES || !URL.canParse(url)) {
    return false;
  }
  const link = new URL(url);
  const hasUserInfo = link.username !== "" || link.password !== "";
  return OPENED_SCHEMES.includes(link.protocol.slice(0, -1)) && link.hostname !== "" && !hasUserInfo;
}

function opened(read: JsonReader): Effect {
  const url = read.optional("url", isString) ?? "";
  return isOpenable(url) ? { kind: "openUrl", url } : { kind: "refused", what: "openUrl" };
}

function copied(read: JsonReader): Effect {
  const text = read.optional("text", isString) ?? "";
  return text.length > MAX_COPIED_CHARS ? { kind: "refused", what: "copyText" } : { kind: "copyText", text };
}

function formShown(read: JsonReader): Effect {
  const form = checkForm(read.object["form"]);
  return form.isValid ? { kind: "showForm", form: form.value } : { kind: "refused", what: "showForm" };
}

function signIn(read: JsonReader): Effect {
  const url = read.optional("url", isString) ?? "";
  return isOpenable(url) ? { kind: "beginSignIn", signInId: read.id("signInId"), url } : { kind: "refused", what: "beginSignIn" };
}

const READERS: Readonly<Record<string, (read: JsonReader) => Effect>> = {
  showToast: (read) => ({ kind: "showToast", tone: read.choiceOr("tone", TONES, "info"), message: shownText(read.optional("message", isString) ?? "", "prose") }),
  copyText: copied,
  openUrl: opened,
  revealJob: (read) => ({ kind: "revealJob", jobId: read.id("jobId") }),
  showForm: formShown,
  beginSignIn: signIn,
  refresh: () => ({ kind: "refresh" }),
};

function effectOf(entry: unknown, path: string): Effect | undefined {
  try {
    const read = new JsonReader(entry, path);
    const kind = read.optional("kind", isString) ?? "";
    return Object.hasOwn(READERS, kind) ? READERS[kind]?.(read) : undefined;
  } catch (error: unknown) {
    if (error instanceof Malformed) {
      return undefined;
    }
    throw error;
  }
}

/** The effects to perform, in order; a malformed entry is left out like an unknown one. */
export function effectsOf(raw: unknown): Effect[] {
  const list = Array.isArray(raw) ? raw.slice(0, MAX_EFFECTS) : [];
  return list.flatMap((entry, index) => effectOf(entry, `effects[${index}]`) ?? []);
}
