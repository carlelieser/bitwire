import { describe, expect, it } from "vitest";

import type { BrowserApi, NativePort } from "../browser/api.ts";
import { HOST_NAME, MAX_IN_FLIGHT, PROTOCOL_VERSION } from "./protocol.ts";
import { openHostSession } from "./session.ts";

class FakeHost implements NativePort {
  readonly posted: Array<{ id: number; type: string }> = [];
  disconnected = false;
  connectedTo: string | undefined;
  private messageListener: (message: unknown) => void = () => {};
  private disconnectListener: (reason: string | undefined) => void = () => {};

  readonly api: BrowserApi = {
    connectNative: (host) => {
      this.connectedTo = host;
      return this;
    },
  };

  postMessage(message: unknown): void {
    this.posted.push(message as { id: number; type: string });
  }
  disconnect(): void {
    this.disconnected = true;
  }
  onMessage(listener: (message: unknown) => void): void {
    this.messageListener = listener;
  }
  onDisconnect(listener: (reason: string | undefined) => void): void {
    this.disconnectListener = listener;
  }
  reply(message: unknown): void {
    this.messageListener(message);
  }
  close(reason?: string): void {
    this.disconnectListener(reason);
  }
  lastId(): number {
    return this.posted[this.posted.length - 1]!.id;
  }
}

function open() {
  const host = new FakeHost();
  return { host, session: openHostSession(host.api) };
}

describe("send", () => {
  it("connects to bitwire.nmhost and gives each request the next id", async () => {
    const { host, session } = open();
    void session.send({ type: "getSettings" });
    void session.send({ type: "listRecent", limit: 3 });
    expect(host.connectedTo).toBe(HOST_NAME);
    expect(host.posted).toEqual([
      { id: 1, type: "getSettings" },
      { id: 2, type: "listRecent", limit: 3 },
    ]);
  });

  it("settles each request with its own reply, in any order", async () => {
    const { host, session } = open();
    const first = session.send({ type: "getSettings" });
    const second = session.send({ type: "getSettings" });
    host.reply({ id: 2, result: "two" });
    host.reply({ id: 1, result: "one" });
    expect(await first).toEqual({ ok: true, value: "one" });
    expect(await second).toEqual({ ok: true, value: "two" });
  });

  it("maps the host's unreachable error to engine_unreachable", async () => {
    const { host, session } = open();
    const pending = session.send({ type: "getSettings" });
    host.reply({ id: 1, error: { kind: "unreachable" } });
    expect(await pending).toEqual({ ok: false, error: { kind: "engine_unreachable" } });
  });

  it("keeps any other host error with its kind and details", async () => {
    const { host, session } = open();
    const pending = session.send({ type: "getSettings" });
    host.reply({ id: 1, error: { kind: "busy", retryAfter: 2 } });
    expect(await pending).toEqual({
      ok: false,
      error: { kind: "host_error", error: { kind: "busy", details: { retryAfter: 2 } } },
    });
  });

  it("refuses the ninth request in flight without posting it", async () => {
    const { host, session } = open();
    for (let n = 0; n < MAX_IN_FLIGHT; n += 1) void session.send({ type: "getSettings" });
    const ninth = await session.send({ type: "getSettings" });
    expect(ninth).toEqual({ ok: false, error: { kind: "too_many_in_flight" } });
    expect(host.posted).toHaveLength(MAX_IN_FLIGHT);
  });

  it("frees a slot when a reply arrives", async () => {
    const { host, session } = open();
    for (let n = 0; n < MAX_IN_FLIGHT; n += 1) void session.send({ type: "getSettings" });
    host.reply({ id: 1, result: null });
    void session.send({ type: "getSettings" });
    expect(host.posted).toHaveLength(MAX_IN_FLIGHT + 1);
  });

  it("refuses an invalid request without posting it", async () => {
    const { host, session } = open();
    const result = await session.send({ type: "open", route: "nowhere" as "main" });
    expect(result).toEqual({
      ok: false,
      error: { kind: "invalid_request", error: { kind: "bad_route", route: "nowhere" } },
    });
    expect(host.posted).toEqual([]);
  });
});

describe("disconnects", () => {
  it("reports host_missing with the browser's reason when the port closes before any reply", async () => {
    const { host, session } = open();
    const pending = session.send({ type: "getSettings" });
    host.close("Specified native messaging host not found.");
    expect(await pending).toEqual({
      ok: false,
      error: { kind: "host_missing", reason: "Specified native messaging host not found." },
    });
    expect(await session.send({ type: "getSettings" })).toEqual({
      ok: false,
      error: { kind: "host_missing", reason: "Specified native messaging host not found." },
    });
  });

  it("keeps the first failure when the caller closes a port that already closed", async () => {
    const { host, session } = open();
    host.close("gone");
    session.close();
    expect(await session.send({ type: "getSettings" })).toEqual({
      ok: false,
      error: { kind: "host_missing", reason: "gone" },
    });
  });

  it("reports disconnected when the port closes after a reply", async () => {
    const { host, session } = open();
    const answered = session.send({ type: "getSettings" });
    host.reply({ id: 1, result: null });
    await answered;
    const pending = session.send({ type: "getSettings" });
    host.close("Native host has exited.");
    expect(await pending).toEqual({
      ok: false,
      error: { kind: "disconnected", reason: "Native host has exited." },
    });
  });

  it("closes the port and settles what waits when closed by the caller", async () => {
    const { host, session } = open();
    const pending = session.send({ type: "getSettings" });
    session.close();
    expect(host.disconnected).toBe(true);
    expect(await pending).toEqual({ ok: false, error: { kind: "disconnected", reason: undefined } });
  });

  it("drops the port on a malformed reply and fails what waits", async () => {
    const { host, session } = open();
    const pending = session.send({ type: "getSettings" });
    host.reply({ nonsense: true });
    const failed = await pending;
    expect(failed.ok).toBe(false);
    if (!failed.ok) expect(failed.error.kind).toBe("protocol_error");
    expect(host.disconnected).toBe(true);
  });

  it("drops the port on a reply to no request", async () => {
    const { host, session } = open();
    const pending = session.send({ type: "getSettings" });
    host.reply({ id: 99, result: null });
    const failed = await pending;
    expect(failed.ok).toBe(false);
    if (!failed.ok) expect(failed.error).toEqual({ kind: "protocol_error", reason: "reply to unknown request 99" });
    expect(host.disconnected).toBe(true);
  });
});

describe("hello", () => {
  const info = { protocol: PROTOCOL_VERSION, app: "0.1.0", engine: "0.1.0" };

  it("sends the protocol number and returns the host's answer", async () => {
    const { host, session } = open();
    const pending = session.hello();
    expect(host.posted).toEqual([{ id: 1, type: "hello", protocol: PROTOCOL_VERSION }]);
    host.reply({ id: host.lastId(), result: info });
    expect(await pending).toEqual({ ok: true, value: info });
  });

  it("asks to update Bitwire when the host's protocol is lower", async () => {
    const { host, session } = open();
    const pending = session.hello();
    host.reply({ id: 1, result: { ...info, protocol: PROTOCOL_VERSION - 1 } });
    expect(await pending).toEqual({
      ok: false,
      error: { kind: "incompatible", fix: "update_bitwire", hostProtocol: PROTOCOL_VERSION - 1 },
    });
  });

  it("asks to update the extension when the host's protocol is higher", async () => {
    const { host, session } = open();
    const pending = session.hello();
    host.reply({ id: 1, result: { ...info, protocol: PROTOCOL_VERSION + 1 } });
    expect(await pending).toEqual({
      ok: false,
      error: { kind: "incompatible", fix: "update_extension", hostProtocol: PROTOCOL_VERSION + 1 },
    });
  });

  it("tells a host that is missing from an engine that is unreachable", async () => {
    const missing = open();
    const missingResult = missing.session.hello();
    missing.host.close("not found");
    const missed = await missingResult;
    expect(missed.ok === false && missed.error.kind).toBe("host_missing");

    const unreachable = open();
    const unreachableResult = unreachable.session.hello();
    unreachable.host.reply({ id: 1, error: { kind: "unreachable" } });
    expect(await unreachableResult).toEqual({ ok: false, error: { kind: "engine_unreachable" } });
  });

  it("treats a hello result of the wrong shape as a protocol error", async () => {
    const { host, session } = open();
    const pending = session.hello();
    host.reply({ id: 1, result: { app: "x" } });
    const failed = await pending;
    expect(failed.ok === false && failed.error.kind).toBe("protocol_error");
  });
});
