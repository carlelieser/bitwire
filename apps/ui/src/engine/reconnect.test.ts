import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";

import type { Connection } from "./connection";
import { startReconnecting } from "./reconnect";
import type { EngineInfo, EngineTransport } from "./transport";

const info: EngineInfo = { engine: "0.0.0", apiVersion: 1, dataDir: "/data", methods: [], generation: 1 };

function transport(connect: () => Promise<EngineInfo>): EngineTransport {
  return { connect, restart: connect, watch: () => () => undefined, call: () => Promise.resolve(null), listen: () => () => undefined, generation: () => 1 };
}

describe("startReconnecting", () => {
  let seen: Connection[];
  const update = (connection: Connection) => seen.push(connection);

  beforeEach(() => {
    vi.useFakeTimers();
    seen = [];
  });
  afterEach(() => vi.useRealTimers());

  it("connects after 1 s", async () => {
    const connect = vi.fn(() => Promise.resolve(info));
    startReconnecting(transport(connect), update);

    await vi.advanceTimersByTimeAsync(999);
    expect(connect).not.toHaveBeenCalled();
    await vi.advanceTimersByTimeAsync(1);

    expect(seen).toEqual([{ kind: "connected", info }]);
  });

  it("retries after 2 s, then 4 s", async () => {
    const connect = vi.fn().mockRejectedValueOnce("down").mockRejectedValueOnce("down").mockResolvedValue(info);
    startReconnecting(transport(connect), update);

    await vi.advanceTimersByTimeAsync(1_000);
    expect(connect).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1_999);
    expect(connect).toHaveBeenCalledTimes(1);
    await vi.advanceTimersByTimeAsync(1);
    expect(connect).toHaveBeenCalledTimes(2);
    await vi.advanceTimersByTimeAsync(4_000);

    expect(seen).toEqual([{ kind: "connected", info }]);
  });

  it("stops after the third attempt and leaves Start failed to the shell, which tells every window (#433)", async () => {
    const stopped = { kind: "stopped", generation: 1 };
    const connect = vi.fn().mockRejectedValueOnce(stopped).mockRejectedValueOnce(stopped).mockRejectedValueOnce({ kind: "failed", cause: "The database is locked.", generation: 1 });
    startReconnecting(transport(connect), update);

    await vi.advanceTimersByTimeAsync(7_000);

    expect(seen).toEqual([]);
    await vi.advanceTimersByTimeAsync(60_000);
    expect(connect).toHaveBeenCalledTimes(3);
  });

  it("stops trying once cancelled", async () => {
    const connect = vi.fn(() => Promise.reject("down"));
    const cancel = startReconnecting(transport(connect), update);

    await vi.advanceTimersByTimeAsync(1_000);
    cancel();
    await vi.advanceTimersByTimeAsync(60_000);

    expect(connect).toHaveBeenCalledTimes(1);
    expect(seen).toEqual([]);
  });

  it("reports nothing when cancelled while connecting", async () => {
    let finish: (value: EngineInfo) => void = () => undefined;
    const connect = vi.fn(() => new Promise<EngineInfo>((resolve) => (finish = resolve)));
    const cancel = startReconnecting(transport(connect), update);

    await vi.advanceTimersByTimeAsync(1_000);
    cancel();
    finish(info);
    await vi.advanceTimersByTimeAsync(0);

    expect(seen).toEqual([]);
  });

  it("does not retry when cancelled while an attempt fails", async () => {
    let fail: (reason: string) => void = () => undefined;
    const connect = vi.fn(() => new Promise<EngineInfo>((_, reject) => (fail = reject)));
    const cancel = startReconnecting(transport(connect), update);

    await vi.advanceTimersByTimeAsync(1_000);
    cancel();
    fail("down");
    await vi.advanceTimersByTimeAsync(60_000);

    expect(connect).toHaveBeenCalledTimes(1);
  });
});
