// The plugin form sheet drawn for its DOM tests, over a gated gateway, a
// manual scheduler, and sends the test answers.

import { render } from "@solidjs/testing-library";

import { checkDescription } from "../plugins/decode";
import { startForm } from "../plugins/form";
import { PluginFormSheet } from "../plugins/PluginFormSheet";
import type { FormDocument } from "../plugins/schema";
import { FormSession } from "../plugins/session";
import type { FolderPicker } from "../shell";
import { GatedPlugins } from "./gatedPlugins";
import { ManualScheduler } from "./manualScheduler";
import { settle } from "./user";

export const EVERY_TYPE = {
  title: "Connect a server",
  message: "Bitwire sends finished downloads here.",
  submit: "Connect",
  fields: [
    { id: "name", type: "string", label: "Name", required: true, description: "Shown in notifications." },
    { id: "notes", type: "text", label: "Notes" },
    { id: "retries", type: "number", label: "Retries", min: 0, max: 5, default: 2 },
    { id: "loud", type: "bool", label: "Loud", default: false },
    { id: "tier", type: "select", label: "Tier", options: [{ value: "free", label: "Free" }, { value: "pro", label: "Pro" }] },
    { id: "kinds", type: "multiselect", label: "Kinds", options: [{ value: "iso", label: "Disk images" }, { value: "zip", label: "Archives" }] },
    { id: "repo", type: "select", label: "Repository", optionsFrom: "repos" },
    { id: "mirrors", type: "list", label: "Mirrors", maxItems: 3 },
    { id: "headers", type: "map", label: "Headers" },
    { id: "token", type: "secret", label: "Token", credentialKey: "token" },
    { id: "server", type: "url", label: "Server", schemes: ["https"] },
    { id: "folder", type: "path", label: "Folder" },
    { id: "test", type: "button", label: "Send a test", action: "test" },
    { id: "about", type: "info", label: "Tokens stay in the system keychain." },
    { id: "extra", type: "string", label: "Extra", visibleWhen: "settings.loud == true" },
  ],
};

/** The text of what an element's `aria-describedby` names, as a screen reader reads it after the name. */
export function described(element: HTMLElement): string {
  const ids = element.getAttribute("aria-describedby")?.split(" ") ?? [];
  return ids.map((id) => document.getElementById(id)?.textContent?.trim() ?? "").join(" ");
}

export const sheet = () => document.querySelector<HTMLElement>(".bw-sheet") ?? document.body;

/** The sheet draws settings too, which may hold a secret, so the fields are read as a description's settings. */
export function formOf(raw: { title: string; message?: string; submit: string; fields: unknown[] }): FormDocument {
  const checked = checkDescription({ version: 1, settings: raw.fields });
  if (!checked.isValid) {
    throw new Error(`test form is not valid: ${checked.problem}`);
  }
  return { title: raw.title, submit: raw.submit, fields: checked.value.settings, ...(raw.message === undefined ? {} : { message: raw.message }) };
}

const CHOSEN: FolderPicker = async () => ({ kind: "chosen", path: "/Users/ada/Downloads" });

export function open(raw: Parameters<typeof formOf>[0] = EVERY_TYPE, pluginName = "ntfy", chooseFolder: FolderPicker = CHOSEN) {
  const form = formOf(raw);
  const plugins = new GatedPlugins();
  const scheduler = new ManualScheduler();
  const sends: { values: Record<string, unknown>; answer: (effects?: unknown[]) => void; refuse: (error: unknown) => void }[] = [];
  let closes = 0;
  const session = new FormSession({
    gateway: plugins.gateway,
    scheduler,
    pluginId: "dev.ntfy",
    surface: "form",
    form: startForm(form.fields),
    jobIds: [],
    send: (values) => new Promise((answer, refuse) => sends.push({ values, answer, refuse })),
    onEffects: () => undefined,
    onSent: () => void (closes += 1),
  });
  render(() => <PluginFormSheet pluginName={pluginName} title={form.title} message={form.message} submitLabel={form.submit} session={session} idPrefix="t" chooseFolder={chooseFolder} onClose={() => void (closes += 1)} />);
  settle();
  return { plugins, scheduler, sends, session, closes: () => closes };
}
