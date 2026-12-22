import { render, screen } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { person } from "../testing/user";
import { ClipboardSetting } from "./ClipboardFields";
import { createEngineSettings } from "./engine";

async function open() {
  const engine = new FakeEngine(SCENARIOS["clipboard-on"], 1_800_000_000);
  const transport = new FakeTransport(engine, { kind: "up" });
  await transport.connect();
  const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
  await vi.advanceTimersByTimeAsync(0);
  render(() => <ClipboardSetting engine={settings} shell={{ clipboardAccess: async () => "allowed" }} label="Watch the clipboard" />);
  await vi.advanceTimersByTimeAsync(0);
  return { engine, field: screen.getByLabelText("Add to Clipboard extensions") as HTMLInputElement, user: person() };
}

describe("the clipboard extensions' Enter key", () => {
  it("changes nothing in an empty field", async () => {
    const { engine, field, user } = await open();
    const patch = vi.spyOn(engine, "settingsPatch");

    field.focus();
    await user.keyboard("{Enter}");
    await vi.advanceTimersByTimeAsync(0);

    expect(patch).not.toHaveBeenCalled();
  });

  it("adds what was typed", async () => {
    const { engine, field, user } = await open();

    await user.type(field, "ISO{Enter}");
    await vi.advanceTimersByTimeAsync(0);

    expect((await engine.settingsGet())["clipboard.extensions"]).toContain("iso");
  });
});
