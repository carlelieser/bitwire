import { screen } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it } from "vitest";

import { toasts } from "../components/toasts";
import { plain } from "../i18n";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindowRefusing } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const told = (name: string) => `${name} isn't on a drive of this computer, so Bitwire didn't open it. Copy it to this computer, then open it.`;
const messages = () => toasts.items.map((toast) => plain(toast.message));

beforeEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

describe("the main window after a start given files that aren't on this computer", () => {
  it("tells about each file by its own name, and opens no add dialog", async () => {
    await mountMainWindowRefusing(["links.txt", "notes.iso"]);

    expect(messages()).toEqual(["links.txt", "notes.iso"].map(told));
    expect(screen.getByText("links.txt").tagName).toBe("BDI");
    expect(screen.getAllByText(/isn't on a drive of this computer/u)).toHaveLength(2);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });

  it("tells them on Start failed, when the engine never comes", async () => {
    await mountMainWindowRefusing(["links.txt"], SCENARIOS["start-failed"]);

    expect(screen.getByRole("alert")).toBeTruthy();
    expect(messages()).toEqual([told("links.txt")]);
    expect(screen.getByText(/isn't on a drive of this computer/u)).toBeTruthy();
  });

  it("holds them through the welcome flow and tells them once the window shows", async () => {
    await mountMainWindowRefusing(["links.txt"], SCENARIOS.welcome);
    expect(messages()).toEqual([]);

    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    expect(messages()).toEqual([told("links.txt")]);
  });
});
