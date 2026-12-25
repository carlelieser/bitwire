import { describe, expect, it } from "vitest";

import { banner, connect, isListDimmed, SLOW_AFTER_MS, STARTING_AFTER_MS, type Connection } from "./connection";
import type { EngineInfo, EngineTransport } from "./transport";

function transport(connectResult: () => Promise<EngineInfo>): EngineTransport {
  return { connect: connectResult, restart: connectResult, watch: () => () => undefined, call: () => Promise.resolve(null), listen: () => () => undefined, generation: () => 1 };
}

async function states(subject: EngineTransport): Promise<Connection[]> {
  const seen: Connection[] = [];
  await connect(subject, () => 1_000, (connection) => seen.push(connection));
  return seen;
}

describe("isListDimmed", () => {
  it("dims the list in every state but connected", () => {
    const info = { engine: "1", apiVersion: 1, dataDir: "/d", methods: [], generation: 1 };
    const dimmed = (connection: Connection) => isListDimmed(connection);

    expect(dimmed({ kind: "connected", info })).toBe(false);
    expect(dimmed({ kind: "stopped" })).toBe(true);
    expect(dimmed({ kind: "restarting" })).toBe(true);
    expect(dimmed({ kind: "connecting", since: 0 })).toBe(true);
  });
});

describe("banner", () => {
  const connecting: Connection = { kind: "connecting", since: 0 };

  it("shows nothing for the first 300 ms", () => {
    expect(banner(connecting, STARTING_AFTER_MS - 1)).toBe("none");
  });

  it("says the engine is starting from 300 ms", () => {
    expect(banner(connecting, STARTING_AFTER_MS)).toBe("starting");
  });

  it("says it is slow from 10 s", () => {
    expect(banner(connecting, SLOW_AFTER_MS)).toBe("slow");
  });

  it("says when the engine stopped or restarts", () => {
    expect(banner({ kind: "stopped" }, 0)).toBe("stopped");
    expect(banner({ kind: "restarting" }, 0)).toBe("restarting");
  });

  it("clears once connected or failed", () => {
    expect(banner({ kind: "connected", info: { engine: "0.0.0", apiVersion: 1, dataDir: "/data", methods: [], generation: 1 } }, SLOW_AFTER_MS)).toBe("none");
    expect(banner({ kind: "failed", cause: "x" }, SLOW_AFTER_MS)).toBe("none");
  });
});

describe("connect", () => {
  it("goes from connecting to connected", async () => {
    const seen = await states(transport(() => Promise.resolve({ engine: "0.0.0", apiVersion: 1, dataDir: "/data", methods: [], generation: 1 })));

    expect(seen).toEqual([
      { kind: "connecting", since: 1_000 },
      { kind: "connected", info: { engine: "0.0.0", apiVersion: 1, dataDir: "/data", methods: [], generation: 1 } },
    ]);
  });

  it("reports the shell's error message as the cause", async () => {
    const seen = await states(transport(() => Promise.reject("The data folder isn't writable.")));

    expect(seen.at(-1)).toEqual({ kind: "failed", cause: "The data folder isn't writable.", generation: 1 });
  });

  it("falls back to a generic cause", async () => {
    const seen = await states(transport(() => Promise.reject(new Error(""))));

    expect(seen.at(-1)).toEqual({ kind: "failed", cause: "Bitwire couldn't start the engine.", generation: 1 });
  });
});

describe("connect, with no session open, takes the shell's state (#433)", () => {
  const joining = (rejection: unknown, newest: number) => ({ ...transport(() => Promise.reject(rejection)), generation: () => newest });

  it("is Start failed, with the shell's cause and reason", async () => {
    const seen = await states(joining({ kind: "failed", cause: "The database is locked.", reason: "other", generation: 0 }, 0));

    expect(seen.at(-1)).toMatchObject({ kind: "failed", cause: "The database is locked.", reason: "other" });
  });

  it("is stopped while the windows reconnect after a session ended", async () => {
    const seen = await states(joining({ kind: "stopped", generation: 1 }, 1));

    expect(seen.at(-1)).toEqual({ kind: "stopped" });
  });

  it("is nothing when it tells of an older connection than the newest the window has heard of", async () => {
    const seen = await states(joining({ kind: "failed", cause: "The database is locked.", generation: 1 }, 2));

    expect(seen).toEqual([{ kind: "connecting", since: 1_000 }]);
  });
});
