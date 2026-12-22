import { render, screen } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { person } from "../testing/user";
import { createEngineSettings } from "./engine";
import { ChoiceSetting } from "./EngineFields";
import { idleExits } from "./values";

const NOW = 1_800_000_000;
const LABEL = "Stop engine when idle";
const flush = () => vi.advanceTimersByTimeAsync(0);

async function open(scenario: keyof typeof SCENARIOS) {
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
  await flush();
  render(() => <ChoiceSetting engine={settings} setting="engine.idle_exit" label={LABEL} options={idleExits} />);
  return { user: person(), engine };
}

const trigger = () => screen.getByRole("button", { name: new RegExp(`^${LABEL}`) }) as HTMLButtonElement;

describe("Stop engine when idle", () => {
  it("shows the engine's 10 minutes and sends Never when chosen", async () => {
    const { user, engine } = await open("all");
    const patch = vi.spyOn(engine, "settingsPatch");

    expect(trigger().textContent).toBe("10 min");
    await user.click(trigger());
    await user.click(screen.getByRole("option", { name: "Never" }));
    await flush();

    expect(patch).toHaveBeenCalledWith({ "engine.idle_exit": "never" });
    expect(trigger().textContent).toBe("Never");
  });

  it("is chosen by keyboard too", async () => {
    const { user, engine } = await open("all");
    const patch = vi.spyOn(engine, "settingsPatch");

    trigger().focus();
    await user.keyboard("{Enter}");
    await user.keyboard("{ArrowDown}{Enter}");
    await flush();

    expect(patch).toHaveBeenCalledWith({ "engine.idle_exit": "30m" });
  });

  it("keeps a time set elsewhere first, as it is", async () => {
    const { user } = await open("idle-exit-file");

    expect(trigger().textContent).toBe("2h");
    await user.click(trigger());

    const offered = screen.getAllByRole("option").map((option) => option.textContent);
    expect(offered).toEqual(["2h", "5 min", "10 min", "30 min", "Never"]);
  });

  it("cannot be changed while the policy locks it", async () => {
    await open("policy-locked");

    expect(trigger().disabled).toBe(true);
    expect(trigger().textContent).toBe("Never");
  });
});
