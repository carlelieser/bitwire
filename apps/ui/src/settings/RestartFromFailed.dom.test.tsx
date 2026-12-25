// Text typed in Settings and not saved yet, across a restart from Start failed
// (P-159): the window stays, with its alert, and keeps what was typed.

import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { RECONNECT_DELAYS_MS } from "../engine/reconnect";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { createFakeShell } from "../preview/shell";
import { FakeTransport } from "../preview/transport";
import { person, settleReads } from "../testing/user";
import { createClientSettingsFor } from "./apply";
import { SettingsWindow } from "./SettingsWindow";

const DROPS_AFTER_MS = 1_000;
const HOST = "proxy.example.com";
const DISCONNECTED = "Settings are unavailable while the engine is disconnected.";

describe("Settings across a restart from Start failed", () => {
  it("keeps the proxy host typed and not yet saved", async () => {
    const scenario = { ...SCENARIOS.proxies, connection: { kind: "drops", afterMs: DROPS_AFTER_MS } } as const;
    const transport = new FakeTransport(new FakeEngine(scenario, 1_800_000_000), scenario.connection);
    const { shell } = createFakeShell({ desktop: scenario.desktop, leftOver: scenario.leftOver, channel: new BroadcastChannel("settings-restart"), addText: "", updateResult: scenario.updateResult, openSettings: () => undefined }, []);
    render(() => {
      const client = createClientSettingsFor(shell);
      return <SettingsWindow transport={transport} shell={shell} client={client} />;
    });
    await settleReads();
    const user = person();
    await user.click(screen.getByRole("button", { name: "Proxies" }));
    await user.click(screen.getByRole("radio", { name: "Manual" }));
    await user.type(screen.getByLabelText("Host"), HOST);

    await vi.advanceTimersByTimeAsync(DROPS_AFTER_MS + RECONNECT_DELAYS_MS.reduce((sum, delay) => sum + delay, 0) + 100);
    await settleReads();
    expect(screen.getByText(DISCONNECTED)).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "Restart engine" }));
    await settleReads();

    expect(screen.queryByText(DISCONNECTED)).toBeNull();
    expect((screen.getByLabelText("Host") as HTMLInputElement).value).toBe(HOST);
  });
});
