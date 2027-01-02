// Only a refusal with a folder rule is the folder's (#400); every other raises the alert.

import { screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { ErrorData } from "../engine/rpc.gen";
import type { FakeEngine } from "../preview/engine";
import { person } from "../testing/user";
import { chooseFolder, openFlow } from "../testing/welcomeFlow";
import type { WelcomeStepSpec } from "./step";
import { BUILT_STEPS } from "./steps";

const THREE_STEPS: readonly WelcomeStepSpec[] = [...BUILT_STEPS, { id: "later", title: () => "A later step", name: () => "A later step", Content: () => <p>later</p>, hasSkip: true }];
const refuse = (engine: FakeEngine, data: ErrorData, text: string) => (engine.settingsPatch = () => Promise.reject(new EngineError({ code: 1104, message: text, data })));
const FOLDER_DATA: ErrorData = { kind: "invalid_input", field: "storage.default_dir", path: "storage.default_dir", rule: { name: "notFound" } };
const folderField = () => screen.getByLabelText("Download folder");

describe("a refusal of a write holding the folder that is not the folder's", () => {
  it.each([
    ["storage", "the state database is read-only"],
    ["internal", "the categories could not be assigned"],
    ["invalid_params", "unknown field `storage.nope`"],
  ] as const)("kind %s raises the alert, with nothing under the field, and Done is not held", async (kind, reason) => {
    const { engine, press } = await openFlow();
    await press("Get started");
    await chooseFolder();
    refuse(engine, { kind }, reason);

    await press("Done");

    const alerts = screen.getAllByRole("alert");
    expect(alerts.map((alert) => alert.textContent)).toEqual([`Bitwire couldn't save your setup: ${reason}.Setup will show again the next time Bitwire starts.`]);
    expect(alerts[0]?.closest(".welcome-refused")).not.toBeNull();
    expect(folderField().getAttribute("aria-describedby")).toBeNull();
    expect(document.activeElement).not.toBe(folderField());
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open Bitwire anyway" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Done" })).toHaveProperty("disabled", false);
  });

  it("includes an invalid_input that names another setting", async () => {
    const { engine, press } = await openFlow();
    await press("Get started");
    await chooseFolder();
    refuse(engine, { kind: "invalid_input", path: "connections.per_job", allowed: { name: "wholeNumber", min: 1, max: 32 } }, "connections.per_job must be from 1 to 32");

    await press("Done");

    expect(screen.getByRole("alert").closest(".welcome-refused")).not.toBeNull();
    expect(screen.getByRole("alert").textContent).toContain(`Bitwire couldn't save your setup: Per download: Enter a whole number from 1 to 32.`);
    expect(folderField().getAttribute("aria-describedby")).toBeNull();
  });

  it("names a setting identified by path, and leaves the alert unnamed for a setting with no label", async () => {
    const { engine, press } = await openFlow();
    await press("Get started");
    await chooseFolder();
    refuse(engine, { kind: "invalid_input", path: "connections.per_job" }, "connections.per_job must be from 1 to 32");

    await press("Done");

    expect(screen.getByRole("alert").textContent).toContain(`Bitwire couldn't save your setup: Per download: must be from 1 to 32.`);

    refuse(engine, { kind: "invalid_input", path: "retry.base" }, "retry.base is too long");
    await press("Try again");
    expect(screen.getByRole("alert").textContent).toContain(`Bitwire couldn't save your setup: is too long.`);
    expect(screen.getByRole("alert").textContent).not.toContain("retry.base");
  });

  it.each([
    ["notFound", "Choose a folder that exists and that Bitwire can save to."],
    ["notADirectory", "Choose a folder that exists and that Bitwire can save to."],
    ["notWritable", "Choose a folder that exists and that Bitwire can save to."],
    ["notAbsolute", "Enter a full folder path."],
  ] as const)("shows a refusal by the rule %s under the field, in the rule's words alone", async (name, words) => {
    const { engine, press } = await openFlow();
    await press("Get started");
    await chooseFolder();
    refuse(engine, { kind: "invalid_input", field: "storage.default_dir", path: "storage.default_dir", rule: { name } }, "storage.default_dir is something the engine words its own way");

    await press("Done");

    expect(screen.getByRole("alert").textContent).toBe(words);
    expect(screen.getByRole("alert").closest(".welcome-refused")).toBeNull();
    expect(screen.getByRole("button", { name: "Done" })).toHaveProperty("disabled", true);
  });

  it("does not take a plain invalid_input with no rule and no field for the folder's: the alert, with no key in it", async () => {
    const { engine, press } = await openFlow();
    await press("Get started");
    await chooseFolder();
    refuse(engine, { kind: "invalid_input" }, "storage.default_dir is odd");

    await press("Done");

    expect(screen.getByRole("alert").closest(".welcome-refused")).not.toBeNull();
    expect(screen.getByRole("alert").textContent).not.toContain("storage.default_dir");
  });
});

describe("a refused write that does not hold the folder", () => {
  it("raises the alert even when it is a plain invalid_input, and holds nothing on step 1", async () => {
    const { engine, press } = await openFlow();
    refuse(engine, { kind: "invalid_input" }, "the mark could not be stored");

    await press("Skip setup");

    expect(screen.getByRole("alert").closest(".welcome-refused")).not.toBeNull();
    expect(screen.getByRole("button", { name: "Try again" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Open Bitwire anyway" })).toBeTruthy();
    expect(screen.getByRole("button", { name: "Get started" })).toHaveProperty("disabled", false);
  });
});

describe("the field's refusal", () => {
  it("is gone after Back and Continue to the step again", async () => {
    const { engine, press } = await openFlow(THREE_STEPS);
    await press("Get started");
    refuse(engine, FOLDER_DATA, "not a folder");
    await person().clear(folderField());
    await person().type(folderField(), "/Users/preview/missing[Enter]");
    await press("Continue");
    expect(screen.getByRole("alert")).toBeTruthy();

    await press("Back");
    await press("Get started");

    expect(screen.queryByRole("alert")).toBeNull();
    expect(screen.getByRole("button", { name: "Continue" })).toHaveProperty("disabled", false);
  });

  it("goes when another write starts, which then shows its own refusal in the alert", async () => {
    const { engine, press } = await openFlow();
    await press("Get started");
    await chooseFolder();
    refuse(engine, FOLDER_DATA, "not a folder");
    await press("Done");
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    refuse(engine, { kind: "internal" }, "the settings are read-only");

    await press("Skip setup");

    const alerts = screen.getAllByRole("alert");
    expect(alerts).toHaveLength(1);
    expect(alerts[0]?.closest(".welcome-refused")).not.toBeNull();
    expect(folderField().getAttribute("aria-describedby")).toBeNull();
  });

  it("goes as soon as another write starts, not when its answer comes", async () => {
    const { engine, press } = await openFlow();
    await press("Get started");
    await chooseFolder();
    refuse(engine, FOLDER_DATA, "not a folder");
    await press("Done");
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    engine.settingsPatch = () => new Promise(() => undefined);

    await press("Skip setup");

    expect(screen.queryByRole("alert")).toBeNull();
    expect(folderField().getAttribute("aria-describedby")).toBeNull();
  });
});
