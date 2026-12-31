import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import { plain } from "../i18n";
import { connect, failureOf } from "./connection";
import { defaultSettingsMessage, startActions, startWithDefaultSettings } from "./failure";
import type { DefaultStart } from "../shell";
import type { EngineTransport } from "./transport";

const CAUSE = "Your settings are invalid: /data/config.toml: connections.per_jobs is not a setting";

describe("startActions", () => {
  it("offers only a restart for any other cause", () => {
    expect(startActions("other").map((action) => action.label)).toEqual(["Restart engine"]);
    expect(startActions(undefined).map((action) => action.label)).toEqual(["Restart engine"]);
    expect(startActions("invalidSettings").map((action) => action.label)).toEqual(["Restart engine"]);
  });

  it("offers only a restart for a policy that cannot be applied, which the administrator fixes and a restart then reads", () => {
    expect(startActions("invalidPolicy").map((action) => action.label)).toEqual(["Restart engine"]);
  });

  it("offers only checking for updates when the data is newer than this version, since a restart cannot help", () => {
    expect(startActions("newerData").map((action) => action.label)).toEqual(["Check for updates"]);
  });

  it("adds restoring a backup for a failed migration", () => {
    expect(startActions("migrationFailed").map((action) => action.label)).toEqual(["Restart engine", "Restore backup"]);
  });

  it("adds starting with default settings for an invalid configuration", () => {
    expect(startActions("invalidConfiguration").map((action) => action.label)).toEqual(["Restart engine", "Start with default settings"]);
  });
});

describe("failureOf", () => {
  it("carries the shell's cause and reason as they came", () => {
    expect(failureOf({ cause: CAUSE, reason: "invalidConfiguration" })).toEqual({ cause: CAUSE, reason: "invalidConfiguration" });
  });

  it("keeps a plain message as a cause without a reason", () => {
    expect(failureOf("The engine stopped while starting.")).toEqual({ cause: "The engine stopped while starting." });
  });

  it("shows the engine's message on the failed connection", async () => {
    const refusing = { connect: () => Promise.reject({ cause: CAUSE, reason: "invalidConfiguration" }), generation: () => 0 } as unknown as EngineTransport;
    const seen: unknown[] = [];

    await connect(refusing, () => 0, (connection) => seen.push(connection));

    expect(seen.at(-1)).toEqual({ kind: "failed", cause: CAUSE, reason: "invalidConfiguration", generation: 0 });
  });

  it("keeps the shell's number for the Start failed it was told, which the default-settings start sends back (#462)", async () => {
    const refusing = { connect: () => Promise.reject({ kind: "failed", cause: CAUSE, reason: "invalidConfiguration", generation: 3 }), generation: () => 2 } as unknown as EngineTransport;
    const seen: unknown[] = [];

    await connect(refusing, () => 0, (connection) => seen.push(connection));

    expect(seen.at(-1)).toMatchObject({ kind: "failed", generation: 3 });
  });
});

function shellAnswering(answer: DefaultStart) {
  const sent: number[] = [];
  const revealed: string[] = [];
  const shell = {
    startWithDefaultSettings: (seenGeneration: number) => (sent.push(seenGeneration), Promise.resolve(answer)),
    revealSetAsideSettings: (name: string) => Promise.resolve(void revealed.push(name)),
  };
  return { shell, sent, revealed };
}

describe("startWithDefaultSettings", () => {
  it("says where the previous settings went, with Reveal to show them", async () => {
    const queue = new ToastQueue();
    const { shell, sent, revealed } = shellAnswering({ kind: "started", savedAs: "config.toml.broken-2026-12-21" });

    const pressed = await startWithDefaultSettings(shell, queue, 4);

    expect(pressed.kind).toBe("started");
    expect(sent).toEqual([4]);
    expect(queue.items[0]?.message).toEqual(defaultSettingsMessage("config.toml.broken-2026-12-21"));
    expect(plain(queue.items[0]?.message ?? "")).toBe("Started with default settings. Your previous settings were saved as config.toml.broken-2026-12-21.");
    expect(queue.items[0]?.action?.label).toBe("Reveal");
    queue.items[0]?.action?.onClick();
    expect(revealed).toEqual(["config.toml.broken-2026-12-21"]);
  });

  it("returns why the engine still did not start, with no toast", async () => {
    const queue = new ToastQueue();
    const shell = {
      startWithDefaultSettings: () => Promise.reject({ cause: "The engine stopped while starting.", reason: "other" }),
      revealSetAsideSettings: () => Promise.resolve(),
    };

    expect(await startWithDefaultSettings(shell, queue, 0)).toEqual({ kind: "refused", cause: "The engine stopped while starting." });
    expect(queue.items).toHaveLength(0);
  });

  it("says the settings were kept, with no action, when another window had started the engine", async () => {
    const queue = new ToastQueue();
    const { shell } = shellAnswering({ kind: "skipped", reason: "connected" });

    const pressed = await startWithDefaultSettings(shell, queue, 0);

    expect(pressed).toEqual({ kind: "skipped", reason: "connected" });
    expect(queue.items.map((toast) => [toast.message, toast.action, toast.severity])).toEqual([["Bitwire's engine was started from another window, so your settings were kept.", undefined, undefined]]);
  });

  it("tells nothing of a newer refusal, which the screen shows in its place", async () => {
    const queue = new ToastQueue();
    const { shell } = shellAnswering({ kind: "skipped", reason: "newerRefusal" });

    const pressed = await startWithDefaultSettings(shell, queue, 0);

    expect(pressed).toEqual({ kind: "skipped", reason: "newerRefusal" });
    expect(queue.items).toHaveLength(0);
  });
});
