// The list the tray's Plugins submenu is drawn from goes to the shell as
// bytes, which it measures before it reads any of them.

import { describe, expect, it, vi } from "vitest";

import { tauriShell } from "./shell";

const invoke = vi.hoisted(() => vi.fn<(command: string, args?: unknown) => Promise<unknown>>());

vi.mock("@tauri-apps/api/core", () => ({ invoke }));
vi.mock("@tauri-apps/api/event", () => ({ emit: () => Promise.resolve(), listen: () => Promise.resolve(() => undefined) }));

describe("tauriShell.setTrayPlugins", () => {
  it("sends the groups as the bytes of their JSON", async () => {
    invoke.mockResolvedValueOnce(undefined);
    const groups = [{ name: "GitHub", items: [{ token: "1.0", label: "Check \u{1F600}" }] }];

    await tauriShell.setTrayPlugins(groups);

    const [command, body] = invoke.mock.calls[0] ?? [];
    expect(command).toBe("set_tray_plugins");
    expect(body).toBeInstanceOf(Uint8Array);
    expect(JSON.parse(new TextDecoder().decode(body as Uint8Array))).toEqual(groups);
  });

  it("rejects when the shell refuses the list", async () => {
    invoke.mockRejectedValueOnce({ kind: "tooLarge", limit: 65_536 });

    await expect(tauriShell.setTrayPlugins([])).rejects.toEqual({ kind: "tooLarge", limit: 65_536 });
  });
});
