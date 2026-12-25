// The plugin form sheet by pointer and keyboard. Each test's order is the
// gated gateway's and gated send's answers, and the manual scheduler.

import { screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { described, open, sheet } from "../testing/pluginFormSheet";
import { person, settle, settleReads } from "../testing/user";
import { wholeText } from "../testing/wholeText";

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
    expect(screen.getByText(wholeText(/Couldn't load the choices: GitHub is rate limiting requests./))).toBeTruthy();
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
    expect(screen.getByText(wholeText("ntfy sent settings Bitwire can't show."))).toBeTruthy();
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
