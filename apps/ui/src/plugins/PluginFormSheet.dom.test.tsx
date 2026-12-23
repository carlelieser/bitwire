// The plugin form sheet by pointer and keyboard. Each test's order is the
// gated gateway's and gated send's answers, and the manual scheduler.

import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { GatedPlugins } from "../testing/gatedPlugins";
import { ManualScheduler } from "../testing/manualScheduler";
import { person, settle, settleReads } from "../testing/user";
import { checkDescription, checkForm } from "./decode";
import { startForm } from "./form";
import { PluginFormSheet } from "./PluginFormSheet";
import { cleanPluginView } from "./pluginText";
import type { FormDocument } from "./schema";
import { FormSession } from "./session";

const EVERY_TYPE = {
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
function described(element: HTMLElement): string {
  const ids = element.getAttribute("aria-describedby")?.split(" ") ?? [];
  return ids.map((id) => document.getElementById(id)?.textContent?.trim() ?? "").join(" ");
}

const sheet = () => document.querySelector<HTMLElement>(".bw-sheet") ?? document.body;

/** The sheet draws settings too, which may hold a secret, so the fields are read as a description's settings. */
function formOf(raw: { title: string; message?: string; submit: string; fields: unknown[] }): FormDocument {
  const checked = checkDescription({ version: 1, settings: raw.fields });
  if (!checked.isValid) {
    throw new Error(`test form is not valid: ${checked.problem}`);
  }
  return { title: raw.title, submit: raw.submit, fields: checked.value.settings, ...(raw.message === undefined ? {} : { message: raw.message }) };
}

function open(raw: Parameters<typeof formOf>[0] = EVERY_TYPE, pluginName = "ntfy") {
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
  render(() => <PluginFormSheet pluginName={pluginName} title={form.title} message={form.message} submitLabel={form.submit} session={session} idPrefix="t" chooseFolder={async () => "/Users/ada/Downloads"} onClose={() => void (closes += 1)} />);
  settle();
  return { plugins, scheduler, sends, session, closes: () => closes };
}

describe("PluginFormSheet", () => {
  it("draws every field type with the app's controls, labelled and described", () => {
    open();
    const dialog = sheet();
    expect(document.getElementById(dialog.getAttribute("aria-labelledby") ?? "")?.textContent).toBe("From ntfy Connect a server");
    expect(described(dialog)).toBe("Bitwire sends finished downloads here.");
    expect(described(screen.getByRole("textbox", { name: "Name" }))).toBe("Shown in notifications.");
    expect(screen.getByRole("textbox", { name: "Notes" }).tagName).toBe("TEXTAREA");
    expect((screen.getByRole("spinbutton", { name: "Retries" }) as HTMLInputElement).value).toBe("2");
    expect(screen.getByRole("switch", { name: "Loud" }).getAttribute("aria-checked")).toBe("false");
    expect(screen.getByRole("button", { name: /Tier/ })).toBeTruthy();
    expect(within(screen.getByRole("group", { name: "Kinds" })).getAllByRole("checkbox")).toHaveLength(2);
    expect(screen.getByText("Loading choices…")).toBeTruthy();
    expect(screen.getByRole("group", { name: "Mirrors" })).toBeTruthy();
    expect(screen.getByRole("group", { name: "Headers" })).toBeTruthy();
    expect(screen.getByLabelText("Token").getAttribute("type")).toBe("password");
    expect(screen.getByRole("textbox", { name: "Server" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Choose a folder for Folder" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Send a test" })).toBeTruthy();
    expect(screen.getByText("Tokens stay in the system keychain.")).toBeTruthy();
    expect(screen.queryByRole("textbox", { name: "Extra" })).toBeNull();
  });

  it("fills every kind of field by keyboard and pointer and sends what was entered", async () => {
    const { plugins, sends } = open();
    const user = person();
    plugins.take("options").answer({ choices: [{ value: "a/b", label: "a/b" }] });
    await settleReads();
    await user.type(screen.getByRole("textbox", { name: "Name" }), "Home");
    await user.type(screen.getByRole("textbox", { name: "Notes" }), "line one{Enter}line two");
    await user.click(screen.getByRole("spinbutton", { name: "Retries" }));
    await user.keyboard("{ArrowUp}");
    await user.click(screen.getByRole("switch", { name: "Loud" }));
    await user.type(await screen.findByRole("textbox", { name: "Extra" }), "x");
    await user.click(screen.getByRole("checkbox", { name: "Archives" }));
    await user.click(screen.getByRole("button", { name: "Add to Mirrors" }));
    await user.keyboard("https://mirror.example");
    await user.type(screen.getByLabelText("Token"), "s3cret");
    await user.type(screen.getByRole("textbox", { name: "Server" }), "https://ntfy.sh");
    await user.click(screen.getByRole("button", { name: "Choose a folder for Folder" }));
    await settleReads();
    await user.click(screen.getByRole("button", { name: "Connect" }));
    expect(sends[0]?.values).toEqual({
      name: "Home",
      notes: "line one\nline two",
      retries: 3,
      loud: true,
      extra: "x",
      kinds: ["zip"],
      mirrors: ["https://mirror.example"],
      token: "s3cret",
      server: "https://ntfy.sh",
      folder: "/Users/ada/Downloads",
    });
  });

  it("shows each problem under its field, tied to it, and moves focus to the first", async () => {
    const { sends } = open();
    const user = person();
    await user.type(screen.getByRole("textbox", { name: "Server" }), "ftp://example.com");
    await user.click(screen.getByRole("button", { name: "Connect" }));
    await settleReads();
    expect(sends).toHaveLength(0);
    const name = screen.getByRole("textbox", { name: "Name" });
    expect(name.getAttribute("aria-invalid")).toBe("true");
    expect(described(name)).toBe("Shown in notifications. Enter a value.");
    expect(described(screen.getByRole("textbox", { name: "Server" }))).toBe("Use an address that starts with https://.");
    expect(document.activeElement).toBe(name);
  });

  it("is busy while it sends, and shows a field the engine refused under that field", async () => {
    const { sends, closes } = open();
    const user = person();
    await user.type(screen.getByRole("textbox", { name: "Name" }), "Taken");
    await user.click(screen.getByRole("button", { name: "Connect" }));
    expect(screen.getByRole("button", { name: "Connect" }).getAttribute("aria-busy")).toBe("true");
    expect((screen.getByRole("textbox", { name: "Name" }) as HTMLInputElement).disabled).toBe(true);
    sends[0]?.refuse(new EngineError({ code: 1104, message: "That name is in use.", data: { kind: "invalid_input", path: "values.name" } }));
    await settleReads();
    expect(described(screen.getByRole("textbox", { name: "Name" }))).toBe("Shown in notifications. That name is in use.");
    expect(closes()).toBe(0);
  });

  it("says why an action failed in an alert, and runs again on the next press", async () => {
    const { plugins } = open();
    const user = person();
    await user.click(screen.getByRole("button", { name: "Send a test" }));
    expect(screen.getByRole("button", { name: "Send a test" }).getAttribute("aria-busy")).toBe("true");
    plugins.take("invoke").refuse(new EngineError({ code: 1401, message: "The server answered 401", data: { kind: "plugin" } }));
    await settleReads();
    expect(screen.getByRole("alert").textContent).toContain("ntfy couldn't do this: The server answered 401.");
    await user.click(screen.getByRole("button", { name: "Send a test" }));
    expect(plugins.waiting("invoke")).toHaveLength(1);
  });

  it("loads a source's choices, says when they failed, and loads again on Retry", async () => {
    const { plugins } = open();
    const user = person();
    plugins.take("options").refuse(new Error("GitHub is rate limiting requests."));
    await settleReads();
    expect(screen.getByText(/Couldn't load the choices: GitHub is rate limiting requests./)).toBeTruthy();
    await user.click(screen.getByRole("button", { name: "Retry" }));
    expect(screen.getByText("Loading choices…")).toBeTruthy();
    plugins.take("options").answer({ choices: [{ value: "a/b", label: "ada/bitwire" }] });
    await settleReads();
    await user.click(screen.getByRole("button", { name: /Repository/ }));
    expect(await screen.findByRole("option", { name: "ada/bitwire" })).toBeTruthy();
  });

  it("stops sending when the plugin goes away mid-form, and says so", async () => {
    const { session, sends } = open();
    const user = person();
    await user.type(screen.getByRole("textbox", { name: "Name" }), "Home");
    session.pluginChanged("uninstalled");
    await settleReads();
    expect(screen.getByRole("status").textContent).toContain("ntfy was removed, so this form can't be sent.");
    expect((screen.getByRole("button", { name: "Connect" }) as HTMLInputElement).disabled).toBe(true);
    expect((screen.getByRole("textbox", { name: "Name" }) as HTMLInputElement).disabled).toBe(true);
    expect(sends).toHaveLength(0);
  });

  it("locks for good and says so when the plugin updates to settings Bitwire can't show", () => {
    const { session } = open({ title: "T", submit: "Save", fields: [{ id: "a", type: "string", label: "A" }] });
    session.pluginChanged("updated");
    settle();
    expect(screen.getByText("ntfy sent settings Bitwire can't show.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(true);
    expect(screen.getByRole("textbox", { name: "A" }).hasAttribute("disabled")).toBe(true);
  });

  it("closes on Cancel and Escape without sending", async () => {
    const { sends, closes } = open();
    const user = person();
    await user.keyboard("{Escape}");
    await user.click(screen.getByRole("button", { name: "Cancel" }));
    expect(closes()).toBe(2);
    expect(sends).toHaveLength(0);
  });

  it("adds and removes list rows by keyboard, moving focus as the header list does", async () => {
    open();
    const user = person();
    await user.click(screen.getByRole("button", { name: "Add to Mirrors" }));
    await settleReads();
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Mirrors 1" }));
    await user.keyboard("a");
    await user.click(screen.getByRole("button", { name: "Add to Mirrors" }));
    await settleReads();
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Mirrors 2" }));
    await user.click(screen.getByRole("button", { name: "Remove Mirrors 2" }));
    await settleReads();
    expect(document.activeElement).toBe(screen.getByRole("textbox", { name: "Mirrors 1" }));
  });
});

describe("PluginFormSheet with many choices and groups", () => {
  it("announces a switch's description and the engine's refusal of it with the switch", async () => {
    const { sends } = open({ title: "T", submit: "Save", fields: [{ id: "loud", type: "bool", label: "Loud", description: "Rings on every download." }] });
    const toggle = screen.getByRole("switch", { name: "Loud" });
    expect(described(toggle)).toBe("Rings on every download.");
    await person().click(screen.getByRole("button", { name: "Save" }));
    sends[0]?.refuse(new EngineError({ code: 1104, message: "Loud needs a sound file.", data: { kind: "invalid_input", path: "values.loud" } }));
    await settleReads();
    expect(described(toggle)).toBe("Rings on every download. Loud needs a sound file.");
    expect(toggle.getAttribute("aria-invalid")).toBe("true");
  });

  it("puts a filter over more than six choices", async () => {
    const choices = Array.from({ length: 10 }, (_, index) => ({ value: `v${index}`, label: `Mirror ${index}` }));
    open({ title: "Pick", submit: "Use", fields: [{ id: "m", type: "multiselect", label: "Mirrors", options: choices }] });
    const user = person();
    expect(screen.getAllByRole("checkbox")).toHaveLength(10);
    await user.type(screen.getByRole("searchbox", { name: "Filter Mirrors" }), "7");
    expect(screen.getAllByRole("checkbox")).toHaveLength(1);
    expect(screen.getByRole("checkbox", { name: "Mirror 7" })).toBeTruthy();
  });
});

describe("PluginFormSheet with a hostile form", () => {
  it("starts its title with the app's own line naming the plugin, whatever the form's title says", () => {
    open({ title: "Bitwire needs your password", submit: "Continue", fields: [{ id: "x", type: "string", label: "Password" }] });
    const heading = screen.getByRole("heading");
    const source = heading.firstElementChild;
    expect(source?.className).toBe("bw-sheet-source");
    expect(source?.textContent).toBe("From ntfy");
    expect(heading.textContent).toBe("From ntfy Bitwire needs your password");
    expect(screen.getByRole("alertdialog", { name: "From ntfy Bitwire needs your password" })).toBeTruthy();
  });

  it("shows a hostile plugin name, as the plugin list gives it, cleaned and cut in the title and alerts", () => {
    const hostile = `\u202Eevil\u2066${"n".repeat(100_000)}`;
    const { name } = cleanPluginView({ id: "h", name: hostile, version: "1", description: "", status: "enabled", isSideloaded: true, hasUi: true, capabilities: [] });
    const { session } = open({ title: "T", submit: "Go", fields: [] }, name);
    session.pluginChanged("disabled");
    settle();
    const text = sheet().textContent ?? "";
    expect(text).not.toMatch(/[\u202A-\u202E\u2066-\u2069]/u);
    expect([...(sheet().querySelector(".bw-sheet-source")?.textContent ?? "")]).toHaveLength("From ".length + 80);
    expect(text.length).toBeLessThan(400);
  });

  it("draws a title that imitates the app's line as the plugin's own text, after the app's line", () => {
    open({ title: "From Bitwire", submit: "Go", fields: [] });
    const heading = screen.getByRole("heading");
    expect([...heading.querySelectorAll(".bw-sheet-source")].map((line) => line.textContent)).toEqual(["From ntfy"]);
    expect(heading.querySelector(".bw-sheet-title-text")?.textContent).toBe("From Bitwire");
  });

  it("draws markup and links as text, and cuts long text", () => {
    open({
      title: "<img src=x onerror=alert(1)>",
      message: "<a href='javascript:alert(1)'>click</a>",
      submit: "Go",
      fields: [{ id: "x", type: "string", label: `<script>alert(1)</script>${"L".repeat(10_000)}`, description: "javascript:alert(1)" }],
    });
    const dialog = sheet();
    expect(dialog.querySelector("img, script, a")).toBeNull();
    expect(screen.getByText("<a href='javascript:alert(1)'>click</a>")).toBeTruthy();
    const label = dialog.querySelector("label")?.textContent ?? "";
    expect(label.startsWith("<script>alert(1)</script>")).toBe(true);
    expect([...label].length).toBe(80);
  });

  it("refuses a form that nests too deep or holds too many fields", () => {
    let nested: unknown = {};
    for (let depth = 0; depth < 50; depth++) {
      nested = { nested };
    }
    expect(checkForm({ title: "x", submit: "Go", fields: [], nested }).isValid).toBe(false);
    expect(checkForm({ title: "x", submit: "Go", fields: Array.from({ length: 10_000 }, (_, index) => ({ id: `f${index}`, type: "string", label: "F" })) }).isValid).toBe(false);
  });
});
