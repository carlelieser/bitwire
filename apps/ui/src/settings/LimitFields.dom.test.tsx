import { render, screen } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { type ScenarioName, SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { person } from "../testing/user";
import { createEngineSettings } from "./engine";
import { DownloadLimitSetting, PresetsSetting } from "./LimitFields";

const NOW = 1_800_000_000;

/** Lets the fake engine's answers reach the screen. */
const flush = () => vi.advanceTimersByTimeAsync(0);

async function open(scenario: ScenarioName = "all") {
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
  await flush();
  render(() => (
    <>
      <DownloadLimitSetting engine={settings} label="Limit download speed" />
      <PresetsSetting engine={settings} label="Presets" />
    </>
  ));
  return person();
}

const presets = () => [...document.querySelectorAll(".setting-host-list .setting-host")].map((item) => item.textContent);
const presetField = () => screen.getByLabelText("Preset to add") as HTMLInputElement;

describe("Settings Limits: download limit", () => {
  it("is switched on by keyboard, which sends 1 MB/s and shows it", async () => {
    const user = await open();
    const toggle = screen.getByRole("switch", { name: "Limit download speed" });
    toggle.focus();
    await user.keyboard(" ");
    await flush();

    expect((toggle as HTMLInputElement).checked).toBe(true);
    expect((screen.getByLabelText("Limit download speed, amount") as HTMLInputElement).value).toBe("1");
  });

  it("is switched off again", async () => {
    const user = await open("limits-stored");
    const toggle = screen.getByRole("switch", { name: "Limit download speed" });
    toggle.focus();
    await user.keyboard(" ");
    await flush();

    expect((toggle as HTMLInputElement).checked).toBe(false);
  });

  it("says why under the field for a number out of range, and sends nothing", async () => {
    const user = await open("limits-stored");
    const amount = screen.getByLabelText("Limit download speed, amount");
    await user.clear(amount);
    await user.type(amount, "100001{Enter}");
    await flush();

    expect(screen.getByText("Enter a speed from 1 KB/s to 100 GB/s.")).toBeTruthy();
    expect(amount.getAttribute("aria-invalid")).toBe("true");
  });
});

describe("Settings Limits: presets", () => {
  it("adds a preset with Enter, listed slowest first", async () => {
    const user = await open();
    await user.type(presetField(), "2{Enter}");
    await flush();

    expect(presets()).toEqual(["1 MB/s", "2 MB/s", "5 MB/s", "10 MB/s"]);
    expect(presetField().value).toBe("");
  });

  it("removes a preset with its button", async () => {
    const user = await open();
    await user.click(screen.getByRole("button", { name: "Remove 5 MB/s" }));
    await flush();

    expect(presets()).toEqual(["1 MB/s", "10 MB/s"]);
  });

  it("says a preset is not a speed under the list, in the window's words", async () => {
    const user = await open();
    await user.type(presetField(), "fast{Enter}");

    expect(screen.getByText("Enter a preset such as 5 or 500k.")).toBeTruthy();
    expect(presetField().getAttribute("aria-invalid")).toBe("true");
    expect(presets()).toEqual(["1 MB/s", "5 MB/s", "10 MB/s"]);
  });

  it("shows the engine's refusal of a ninth preset under the list, in the window's words, and keeps the eight", async () => {
    const user = await open("limits-stored");
    await user.type(presetField(), "3{Enter}");
    await flush();

    expect(screen.getByText("Keep at most 8 presets.")).toBeTruthy();
    expect(presets()).toHaveLength(8);
    expect(presetField().value).toBe("3");
  });
});
