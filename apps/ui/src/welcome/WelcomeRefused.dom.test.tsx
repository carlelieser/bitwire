import { fireEvent, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { SCENARIOS } from "../preview/scenario";
import { person, settleReads } from "../testing/user";
import { CHOSEN, chooseFolder, DEFAULT_FOLDER, openFlow } from "../testing/welcomeFlow";
import type { WelcomeStepSpec } from "./step";
import { BUILT_STEPS } from "./steps";

const THREE_STEPS: readonly WelcomeStepSpec[] = [...BUILT_STEPS, { id: "later", title: () => "A later step", name: () => "A later step", Content: () => <p>later</p>, hasSkip: true }];
const FOLDER_WORDS = "Choose a folder that exists and that Bitwire can save to.";
const SAVE_FAILED = "Bitwire couldn't save your setup: ";
const NEXT_START = "Setup will show again the next time Bitwire starts.";

async function typeFolder(text: string) {
  const field = screen.getByLabelText("Download folder");
  await person().clear(field);
  await person().type(field, `${text}[Enter]`);
}

describe("a refused last write", () => {
  it("from Done, for a folder the engine refuses: the field says why, no alert repeats it, and Done waits", async () => {
    const { press, read, onFinish } = await openFlow();
    await press("Get started");
    await person().click(screen.getByRole("switch", { name: "Sort into category folders" }));
    await typeFolder("/Users/preview/missing");

    await press("Done");

    const field = screen.getByLabelText("Download folder");
    const messages = screen.getAllByRole("alert");
    expect(messages.map((message) => message.textContent)).toEqual([FOLDER_WORDS]);
    expect(messages[0]?.id).toBe(field.getAttribute("aria-describedby"));
    expect(messages[0]?.closest(".welcome-refused")).toBeNull();
    expect(screen.queryByText(NEXT_START)).toBeNull();
    expect(screen.queryByRole("button", { name: "Try again" })).toBeNull();
    expect(screen.queryByRole("button", { name: "Open Bitwire anyway" })).toBeNull();
    expect(document.activeElement).toBe(field);
    expect(screen.getByRole("button", { name: "Done" })).toHaveProperty("disabled", true);
    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("Where should downloads go?");
    const view = await read();
    expect([view["storage.default_dir"], view["storage.sort_by_category"], view["welcome.version"]]).toEqual([DEFAULT_FOLDER, false, 0]);
    expect(onFinish).not.toHaveBeenCalled();
  });

  it("holds Done after a refused folder until the field is edited, then writes what it holds", async () => {
    const { press, onFinish } = await openFlow();
    await press("Get started");
    await typeFolder("/Users/preview/missing");
    await press("Done");

    await person().type(screen.getByLabelText("Download folder"), "x");

    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("button", { name: "Done" })).toHaveProperty("disabled", false);
    await typeFolder(CHOSEN);
    await press("Done");
    expect(onFinish).toHaveBeenCalledOnce();
  });

  it("holds Done after a refused folder until another folder is chosen", async () => {
    const { press, onFinish } = await openFlow();
    await press("Get started");
    await typeFolder("/Users/preview/missing");
    await press("Done");

    await chooseFolder();

    expect(screen.queryByRole("alert")).toBeNull();
    await press("Done");
    expect(onFinish).toHaveBeenCalledOnce();
  });

  it("never shows a settings key, whatever the engine's message says", async () => {
    const { press } = await openFlow();
    await press("Get started");
    await typeFolder("/Users/preview/read-only");

    await press("Done");

    expect(document.body.textContent).not.toContain("storage.");
    expect(screen.getByRole("alert").textContent).toBe(FOLDER_WORDS);
  });

  it("from Skip setup: says why with the engine's reason, and Skip setup was the write", async () => {
    const { engine, press, onFinish } = await openFlow();
    engine.settingsPatch = () => Promise.reject(new EngineError({ code: -32603, message: "the settings are read-only", data: { kind: "internal" } }));

    await press("Skip setup");

    expect(screen.getByRole("alert").textContent).toBe(`${SAVE_FAILED}\u2068the settings are read-only\u2069.${NEXT_START}`);
    expect(onFinish).not.toHaveBeenCalled();
  });

  it("Try again sends the same patch once more, and finishes when the engine takes it", async () => {
    const { engine, press, patch, onFinish } = await openFlow();
    await press("Get started");
    await chooseFolder();
    const real = engine.settingsPatch.bind(engine);
    let refusals = 1;
    engine.settingsPatch = (params) => (refusals-- > 0 ? Promise.reject(new Error("the disk is busy")) : real(params));
    await press("Done");

    await press("Try again");

    expect(patch).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(onFinish).toHaveBeenCalledOnce();
    expect((await engine.settingsGet())["storage.default_dir"]).toBe(CHOSEN);
  });

  it("Try again sends what the step holds now, not the refused patch", async () => {
    const { engine, press, onFinish } = await openFlow();
    await press("Get started");
    await chooseFolder();
    const sent: unknown[] = [];
    engine.settingsPatch = (params) => (sent.push(params), Promise.reject(new Error("the disk is busy")));
    await press("Done");
    await person().click(screen.getByRole("switch", { name: "Sort into category folders" }));

    await press("Try again");

    expect(sent).toEqual([
      { "storage.default_dir": CHOSEN, "welcome.version": 1 },
      { "storage.default_dir": CHOSEN, "storage.sort_by_category": true, "welcome.version": 1 },
    ]);
    expect(onFinish).not.toHaveBeenCalled();
  });

  it("keeps the alert, and focus on Try again, while the retry is under way", async () => {
    const { engine, press } = await openFlow();
    engine.settingsPatch = () => Promise.reject(new Error("the disk is busy"));
    await press("Skip setup");
    const first = screen.getByRole("alert");
    let release: (() => void) | undefined;
    engine.settingsPatch = () => new Promise((_, reject) => (release = () => reject(new Error("the disk is still busy"))));

    await person().click(screen.getByRole("button", { name: "Try again" }));

    expect(screen.getByRole("alert")).toBe(first);
    const again = screen.getByRole("button", { name: "Try again" });
    expect(again.getAttribute("aria-busy")).toBe("true");
    expect(document.activeElement).toBe(again);
    release?.();
    await settleReads();
    expect(screen.getByRole("alert")).not.toBe(first);
    expect(screen.getByRole("alert").textContent).toContain("the disk is still busy\u2069.");
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Try again" }));
  });

  it("announces the same refusal again as a new alert", async () => {
    const { engine, press } = await openFlow();
    engine.settingsPatch = () => Promise.reject(new Error("the disk is busy"));
    await press("Skip setup");
    const first = screen.getByRole("alert");

    await press("Try again");

    expect(screen.getByRole("alert")).not.toBe(first);
  });

  it("Open Bitwire anyway writes nothing and leaves the flow to its owner", async () => {
    const { engine, press, onLeave, onFinish } = await openFlow();
    await press("Get started");
    await chooseFolder();
    const sent: unknown[] = [];
    engine.settingsPatch = (params) => (sent.push(params), Promise.reject(new Error("the disk is busy")));
    await press("Done");

    await press("Open Bitwire anyway");

    expect(onLeave).toHaveBeenCalledOnce();
    expect(onFinish).not.toHaveBeenCalled();
    expect(sent).toHaveLength(1);
    const view = await engine.settingsGet();
    expect([view["welcome.version"], view["storage.default_dir"]]).toEqual([0, DEFAULT_FOLDER]);
  });

  it("is gone when the person goes Back, so a later step does not show it", async () => {
    const { press } = await openFlow(THREE_STEPS);
    await press("Get started");
    await typeFolder("/Users/preview/missing");
    await press("Continue");
    expect(screen.getByRole("alert")).toBeTruthy();

    await press("Back");

    expect(screen.queryByRole("alert")).toBeNull();
  });
});

describe("a folder that fails its check", () => {
  it("holds Done, with the row's message showing, until the field passes", async () => {
    const { press, patch } = await openFlow();
    await press("Get started");

    await typeFolder("relative/folder");

    expect(screen.queryByText("Enter a full folder path.")).toBeNull();
    await press("Done");
    expect(patch).toHaveBeenCalledTimes(1);
    expect(screen.getByText("Enter a full folder path.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Done" })).toHaveProperty("disabled", true);
    fireEvent.click(screen.getByRole("button", { name: "Done" }));
    expect(patch).toHaveBeenCalledTimes(1);
    await typeFolder(CHOSEN);
    expect(screen.getByRole("button", { name: "Done" })).toHaveProperty("disabled", false);
  });

  it("returns to the default folder when the field is cleared", async () => {
    const { press, patch } = await openFlow();
    await press("Get started");
    await chooseFolder();
    await typeFolder("relative/folder");

    await person().clear(screen.getByLabelText("Download folder"));
    await person().tab();

    expect((screen.getByLabelText("Download folder") as HTMLInputElement).value).toBe(DEFAULT_FOLDER);
    expect(screen.queryByText("Enter a full folder path.")).toBeNull();
    await press("Done");
    expect(patch).toHaveBeenCalledExactlyOnceWith({ "welcome.version": 1 });
  });

  it("holds Continue on a step before the last, and Skip and Back still leave", async () => {
    const { press } = await openFlow(THREE_STEPS);
    await press("Get started");
    await typeFolder("relative/folder");
    await press("Continue");

    expect(screen.getByText("Enter a full folder path.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Continue" })).toHaveProperty("disabled", true);
    await press("Skip");

    expect(screen.getByRole("heading", { level: 1 }).textContent).toBe("A later step");
    expect(screen.getByRole("button", { name: "Done" })).toHaveProperty("disabled", false);
  });
});

describe("two presses during a write", () => {
  it("send one patch", async () => {
    const { engine, press } = await openFlow();
    await press("Get started");
    let sent = 0;
    let release: (() => void) | undefined;
    engine.settingsPatch = () => (sent++, new Promise((resolve) => (release = () => resolve(engine.settingsGet()))));

    const done = screen.getByRole("button", { name: "Done" });
    fireEvent.click(done);
    fireEvent.click(done);
    release?.();
    await settleReads();

    expect(sent).toBe(1);
  });
});

describe("a mark the settings report as fixed", () => {
  it("is never written: Done writes the held choices alone and closes the flow", async () => {
    const { press, patch, onFinish } = await openFlow(BUILT_STEPS, SCENARIOS["welcome-fixed"]);
    await press("Get started");
    await chooseFolder();

    await press("Done");

    expect(patch).toHaveBeenCalledExactlyOnceWith({ "storage.default_dir": CHOSEN });
    expect("welcome.version" in (patch.mock.calls[0]?.[0] ?? {})).toBe(false);
    expect(screen.queryByRole("alert")).toBeNull();
    expect(onFinish).toHaveBeenCalledOnce();
  });

  it("is never written: Done with nothing held writes nothing and closes the flow", async () => {
    const { press, patch, onFinish } = await openFlow(BUILT_STEPS, SCENARIOS["welcome-fixed"]);
    await press("Get started");

    await press("Done");

    expect(patch).not.toHaveBeenCalled();
    expect(onFinish).toHaveBeenCalledOnce();
  });

  it("is never written: Skip setup writes nothing and closes the flow", async () => {
    const { press, patch, onFinish } = await openFlow(BUILT_STEPS, SCENARIOS["welcome-fixed"]);

    await press("Skip setup");

    expect(patch).not.toHaveBeenCalled();
    expect(onFinish).toHaveBeenCalledOnce();
  });

  it("still shows P-102's way out for a refused write that is not the mark", async () => {
    const { engine, press } = await openFlow(BUILT_STEPS, SCENARIOS["welcome-fixed"]);
    await press("Get started");
    await chooseFolder();
    engine.settingsPatch = () => Promise.reject(new Error("the disk is busy"));

    await press("Done");

    expect(screen.getByRole("button", { name: "Open Bitwire anyway" })).toBeTruthy();
  });
});
