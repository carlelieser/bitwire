// The plugin form sheet with many choices and groups, and with a hostile
// form. Each test's order is the gated gateway's and gated send's answers,
// and the manual scheduler.

import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { described, open, sheet } from "../testing/pluginFormSheet";
import { person, settle, settleReads } from "../testing/user";
import { checkForm } from "./decode";
import { cleanPluginView } from "./pluginText";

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
