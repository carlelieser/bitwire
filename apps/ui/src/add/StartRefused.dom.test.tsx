import { screen } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it } from "vitest";

import { toasts } from "../components/toasts";
import { plain } from "../i18n";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindowRefusing, mountMainWindowWithElsewhereLists, mountMainWindowWithEmptyLists } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const told = (name: string) => `${name} isn't on one of this computer's own drives, so Bitwire didn't open it. Copy it to one, then open it.`;
const empty = (name: string) => `${name} has no links to add.`;
const none = (name: string) => `None of the links in ${name} can be added: they name files that aren't on one of this computer's own drives.`;
const messages = () => toasts.items.map((toast) => plain(toast.message));

beforeEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

describe("the main window after a start given lists with no link", () => {
  it("tells about each by its own name, one toast each, and opens no add dialog", async () => {
    await mountMainWindowWithEmptyLists(["one.txt", "two.txt"]);

    expect(messages()).toEqual(["one.txt", "two.txt"].map(empty));
    expect(screen.getByText("one.txt").tagName).toBe("BDI");
    expect(screen.getAllByText(/^has no links to add\./u)).toHaveLength(2);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });

  it("holds them through the welcome flow and tells them once the window shows", async () => {
    await mountMainWindowWithEmptyLists(["one.txt"], SCENARIOS.welcome);
    expect(messages()).toEqual([]);

    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    expect(messages()).toEqual([empty("one.txt")]);
  });
});

describe("the main window after a start given a list whose every link is on another host", () => {
  it("tells it by the list's name, in words that don't say it has no links, and opens no add dialog", async () => {
    await mountMainWindowWithElsewhereLists(["links.txt"]);

    expect(messages()).toEqual([none("links.txt")]);
    expect(screen.getByText("links.txt").tagName).toBe("BDI");
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });
});

describe("the main window after a start given files that aren't on this computer", () => {
  it("tells about each file by its own name, and opens no add dialog", async () => {
    await mountMainWindowRefusing(["links.txt", "notes.iso"]);

    expect(messages()).toEqual(["links.txt", "notes.iso"].map(told));
    expect(screen.getByText("links.txt").tagName).toBe("BDI");
    expect(screen.getAllByText(/isn't on one of this computer's own drives/u)).toHaveLength(2);
    expect(document.querySelector('[role="dialog"]')).toBeNull();
  });

  it("tells them on Start failed, when the engine never comes", async () => {
    await mountMainWindowRefusing(["links.txt"], SCENARIOS["start-failed"]);

    expect(screen.getByRole("alert")).toBeTruthy();
    expect(messages()).toEqual([told("links.txt")]);
    expect(screen.getByText(/isn't on one of this computer's own drives/u)).toBeTruthy();
  });

  it("holds them through the welcome flow and tells them once the window shows", async () => {
    await mountMainWindowRefusing(["links.txt"], SCENARIOS.welcome);
    expect(messages()).toEqual([]);

    await person().click(screen.getByRole("button", { name: "Skip setup" }));
    await settleReads();

    expect(messages()).toEqual([told("links.txt")]);
  });
});
