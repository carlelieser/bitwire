import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { SCENARIOS } from "../preview/scenario";
import { person, settleReads } from "../testing/user";
import { CHOSEN, chooseFolder, DEFAULT_FOLDER, openFlow, valuesOtherThanMark } from "../testing/welcomeFlow";
import type { WelcomeStepSpec } from "./step";
import { BUILT_STEPS } from "./steps";

const stubStep = (id: string, title: string): WelcomeStepSpec => ({ id, title: () => title, name: () => title, Content: () => <p>{title} content</p>, hasSkip: true });
const THREE_STEPS = [...BUILT_STEPS, stubStep("later", "A later step")];
const open = openFlow;

const titleIs = (text: string) => expect(screen.getByRole("heading", { level: 1 }).textContent).toBe(text);

describe("the welcome flow's first step", () => {
  it("says what Bitwire is and offers Get started beside Skip setup", async () => {
    await open();

    titleIs("Welcome to Bitwire");
    expect(screen.getByText("Downloads that resume, run on schedule, and keep going when the window is closed.")).toBeTruthy();
    expect(screen.getAllByRole("button").map((button) => button.textContent)).toEqual(["Skip setup", "Get started"]);
  });

  it("starts with the title focused, which a screen reader reads with the progress", async () => {
    await open();

    const title = screen.getByRole("heading", { level: 1 });
    expect(document.activeElement).toBe(title);
    expect(title.getAttribute("aria-describedby")).toBe("welcome-progress");
    expect(document.getElementById("welcome-progress")?.textContent).toBe("Step \u20681\u2069 of \u20682\u2069");
  });

  it("draws the progress under the title", async () => {
    await open();

    const title = screen.getByRole("heading", { level: 1 });
    expect(title.nextElementSibling?.id).toBe("welcome-progress");
  });

  it("writes nothing when Get started goes on", async () => {
    const { press, read, patch } = await open();

    await press("Get started");

    titleIs("Where should downloads go?");
    expect(patch).not.toHaveBeenCalled();
    expect((await read())["welcome.version"]).toBe(0);
  });
});

describe("the download folder step", () => {
  it("shows Settings' own labels and the engine's folder, sorting off", async () => {
    const { press } = await open();

    await press("Get started");

    expect((screen.getByLabelText("Download folder") as HTMLInputElement).value).toBe(DEFAULT_FOLDER);
    expect(screen.getByRole("switch", { name: "Sort into category folders" })).toHaveProperty("checked", false);
  });

  it("moves focus to the new title and reads the new progress", async () => {
    const { press } = await open();

    await press("Get started");

    expect(document.activeElement).toBe(screen.getByRole("heading", { level: 1 }));
    expect(document.getElementById("welcome-progress")?.textContent).toBe("Step \u20682\u2069 of \u20682\u2069");
  });

  it("is completable by keyboard alone, in reading order", async () => {
    const { press, read } = await open();
    await press("Get started");
    const user = person();
    const focused = () => document.activeElement?.getAttribute("aria-label") ?? document.activeElement?.textContent;

    const order: (string | null | undefined)[] = [];
    for (let stop = 0; stop < 7; stop++) {
      await user.tab();
      order.push(focused());
    }
    expect(order).toEqual(["Download folder", "Choose…", "Sort into category folders", "Back", "Skip setup", "Skip", "Done"]);
    await user.keyboard("[Enter]");
    await settleReads();

    expect((await read())["welcome.version"]).toBe(1);
  });

  it("applies the folder and the sorting together with the mark when Done is pressed", async () => {
    const { press, read, patch, onFinish } = await open();
    await press("Get started");

    await chooseFolder();
    await person().click(screen.getByRole("switch", { name: "Sort into category folders" }));
    expect(patch).not.toHaveBeenCalled();
    await press("Done");

    expect(patch).toHaveBeenCalledOnce();
    expect(patch).toHaveBeenCalledWith({ "storage.default_dir": CHOSEN, "storage.sort_by_category": true, "welcome.version": 1 });
    const view = await read();
    expect([view["storage.default_dir"], view["storage.sort_by_category"], view["welcome.version"]]).toEqual([CHOSEN, true, 1]);
    expect(onFinish).toHaveBeenCalledOnce();
  });

  it("shows the folder chosen before it is applied, and the engine still has the old one", async () => {
    const { press, read } = await open();
    await press("Get started");

    await chooseFolder();

    expect((screen.getByLabelText("Download folder") as HTMLInputElement).value).toBe(CHOSEN);
    expect((await read())["storage.default_dir"]).toBe(DEFAULT_FOLDER);
  });

  it("writes the sorting under its own key", async () => {
    const { press, read } = await open();
    await press("Get started");

    await person().click(screen.getByRole("switch", { name: "Sort into category folders" }));
    await press("Done");

    expect((await read())["storage.sort_by_category"]).toBe(true);
  });

  it("disables the controls the policy fixes, and Done writes only the mark", async () => {
    const { press, patch } = await open(BUILT_STEPS, SCENARIOS["welcome-policy"]);
    await press("Get started");

    expect(screen.getByLabelText("Download folder")).toHaveProperty("disabled", true);
    expect(screen.getByRole("switch", { name: "Sort into category folders" })).toHaveProperty("disabled", true);
    expect(screen.getAllByText("Set by your organization's policy.")).toHaveLength(2);
    await press("Done");

    expect(patch).toHaveBeenCalledWith({ "welcome.version": 1 });
  });
});

describe("Skip, Back and Skip setup", () => {
  it("Skip leaves the step as it was and goes on; coming back shows it as it was", async () => {
    const { press, read, patch } = await open(THREE_STEPS);
    await press("Get started");
    await chooseFolder();

    await press("Skip");

    titleIs("A later step");
    expect(patch).not.toHaveBeenCalled();
    await press("Back");
    expect((screen.getByLabelText("Download folder") as HTMLInputElement).value).toBe(DEFAULT_FOLDER);
    expect((await read())["storage.default_dir"]).toBe(DEFAULT_FOLDER);
  });

  it("Back returns to the previous step without applying this one", async () => {
    const { press, patch } = await open();
    await press("Get started");
    await chooseFolder();

    await press("Back");

    titleIs("Welcome to Bitwire");
    expect(patch).not.toHaveBeenCalled();
    await press("Get started");
    expect((screen.getByLabelText("Download folder") as HTMLInputElement).value).toBe(DEFAULT_FOLDER);
    await press("Done");
    expect(patch).toHaveBeenCalledExactlyOnceWith({ "welcome.version": 1 });
  });

  it("Skip on the last step finishes with the mark alone", async () => {
    const { press, read, patch, onFinish } = await open();
    await press("Get started");
    await chooseFolder();

    await press("Skip");

    expect(patch).toHaveBeenCalledExactlyOnceWith({ "welcome.version": 1 });
    expect((await read())["storage.default_dir"]).toBe(DEFAULT_FOLDER);
    expect(onFinish).toHaveBeenCalledOnce();
  });

  it("Skip setup writes the mark and changes no setting, discarding what the step held", async () => {
    const { press, read, onFinish } = await open(THREE_STEPS);
    const before = await read();
    await press("Get started");
    await chooseFolder();
    await person().click(screen.getByRole("switch", { name: "Sort into category folders" }));

    await press("Skip setup");

    const after = await read();
    expect(after["welcome.version"]).toBe(1);
    expect(valuesOtherThanMark(after)).toEqual(valuesOtherThanMark(before));
    expect(onFinish).toHaveBeenCalledOnce();
  });

  it("Skip setup on step 1 leaves every setting at its default", async () => {
    const { press, read } = await open();

    await press("Skip setup");

    const view = await read();
    expect([view["storage.default_dir"], view["storage.sort_by_category"], view["welcome.version"]]).toEqual([DEFAULT_FOLDER, false, 1]);
  });

  it("Skip setup that the engine refuses keeps the flow open with the reason", async () => {
    const { engine, press, onFinish } = await open();
    engine.settingsPatch = () => Promise.reject(new Error("the settings are read-only"));

    await press("Skip setup");

    expect(screen.getByRole("alert").textContent).toContain("the settings are read-only");
    expect(onFinish).not.toHaveBeenCalled();
  });
});

describe("the step list", () => {
  it("drives the progress, the buttons and where the flow ends", async () => {
    const { press, patch, onFinish } = await open([stubStep("one", "First"), stubStep("two", "Second"), stubStep("three", "Third")]);
    const buttons = () => screen.getAllByRole("button").map((button) => button.textContent);

    expect(document.getElementById("welcome-progress")?.textContent).toBe("Step \u20681\u2069 of \u20683\u2069");
    expect(buttons()).toEqual(["Skip setup", "Skip", "Continue"]);
    await press("Continue");
    expect(buttons()).toEqual(["Back", "Skip setup", "Skip", "Continue"]);
    await press("Continue");
    expect(document.getElementById("welcome-progress")?.textContent).toBe("Step \u20683\u2069 of \u20683\u2069");
    expect(buttons()).toEqual(["Back", "Skip setup", "Skip", "Done"]);
    expect(onFinish).not.toHaveBeenCalled();
    await press("Done");

    expect(patch).toHaveBeenCalledExactlyOnceWith({ "welcome.version": 1 });
    expect(onFinish).toHaveBeenCalledOnce();
  });

  it("applies a step's choices on Continue, before the last step", async () => {
    const { press, read, patch } = await open(THREE_STEPS);
    await press("Get started");
    await chooseFolder();

    await press("Continue");

    titleIs("A later step");
    expect(patch).toHaveBeenCalledExactlyOnceWith({ "storage.default_dir": CHOSEN });
    expect((await read())["welcome.version"]).toBe(0);
  });
});
