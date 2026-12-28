import { describe, expect, it } from "vitest";

import { decodeHello, decodeReply, encodeRequest } from "./codec.ts";
import { MAX_FRAME_BYTES, type Request } from "./protocol.ts";

const hello: Request = { id: 1, type: "hello", protocol: 1 };

describe("encodeRequest", () => {
  it("passes a valid request through unchanged", () => {
    const sent: Request = {
      id: 7,
      type: "capture",
      inputs: [{ input: "https://example.com/a.zip", name: "a.zip" }],
      options: { referrer: "https://example.com/page", headers: [{ name: "X-A", value: "b" }] },
    };
    expect(encodeRequest(sent)).toEqual({ ok: true, value: sent });
  });

  it.each([-1, 1.5, Number.NaN, Number.MAX_SAFE_INTEGER + 1])("refuses the id %s", (id) => {
    const result = encodeRequest({ ...hello, id });
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error.kind).toBe("bad_id");
  });

  it.each(["main", "job/01JABC", "add"])("accepts the route %s", (route) => {
    const result = encodeRequest({ id: 1, type: "open", route: route as "main" });
    expect(result.ok).toBe(true);
  });

  it.each(["", "job/", "add/01JXYZ", "job/a/b", "other/1", "job/a b", "https://example.com"])(
    "refuses the route %j",
    (route) => {
      const result = encodeRequest({ id: 1, type: "open", route: route as "main" });
      expect(result).toEqual({ ok: false, error: { kind: "bad_route", route } });
    },
  );

  it("carries the add's links", () => {
    const sent: Request = { id: 2, type: "open", route: "add", links: ["https://example.com/a"] };
    expect(encodeRequest(sent)).toEqual({ ok: true, value: sent });
  });

  it("refuses a frame over 1 MiB and reports its size", () => {
    const big: Request = { id: 1, type: "capture", inputs: [{ input: "a".repeat(MAX_FRAME_BYTES) }] };
    const result = encodeRequest(big);
    expect(result.ok).toBe(false);
    if (!result.ok && result.error.kind === "too_large") {
      expect(result.error.bytes).toBeGreaterThan(MAX_FRAME_BYTES);
    } else {
      throw new Error(`expected too_large, got ${JSON.stringify(result)}`);
    }
  });

  it("accepts a frame of exactly 1 MiB and refuses one byte more", () => {
    const empty: Request = { id: 1, type: "capture", inputs: [{ input: "" }] };
    const overhead = new TextEncoder().encode(JSON.stringify(empty)).length;
    const exact: Request = { ...empty, inputs: [{ input: "a".repeat(MAX_FRAME_BYTES - overhead) }] };
    const over: Request = { ...empty, inputs: [{ input: "a".repeat(MAX_FRAME_BYTES - overhead + 1) }] };
    expect(encodeRequest(exact).ok).toBe(true);
    expect(encodeRequest(over)).toEqual({ ok: false, error: { kind: "too_large", bytes: MAX_FRAME_BYTES + 1 } });
  });

  it("accepts the id 0", () => {
    expect(encodeRequest({ ...hello, id: 0 }).ok).toBe(true);
  });

  it("counts a frame's size in UTF-8 bytes, not characters", () => {
    const filler = "é".repeat(MAX_FRAME_BYTES / 2 - 200);
    const fits = encodeRequest({ id: 1, type: "capture", inputs: [{ input: filler }] });
    expect(fits.ok).toBe(true);
    const over = encodeRequest({ id: 1, type: "capture", inputs: [{ input: filler + "é".repeat(200) }] });
    expect(over.ok).toBe(false);
  });
});

describe("decodeReply", () => {
  it("reads a result", () => {
    expect(decodeReply({ id: 3, result: { jobs: [] } })).toEqual({
      ok: true,
      value: { id: 3, outcome: { type: "result", result: { jobs: [] } } },
    });
  });

  it("reads an error with its kind and the rest as details", () => {
    expect(decodeReply({ id: 4, error: { kind: "unreachable", message: "no engine" } })).toEqual({
      ok: true,
      value: {
        id: 4,
        outcome: { type: "error", error: { kind: "unreachable", details: { message: "no engine" } } },
      },
    });
  });

  it.each([
    ["not an object", 5],
    ["null", null],
    ["an array", []],
    ["no id", { result: 1 }],
    ["a string id", { id: "1", result: 1 }],
    ["a negative id", { id: -1, result: 1 }],
    ["neither result nor error", { id: 1 }],
    ["both result and error", { id: 1, result: 1, error: { kind: "x" } }],
    ["an unknown field", { id: 1, result: 1, extra: true }],
    ["an error that is not an object", { id: 1, error: "x" }],
    ["an error without a kind", { id: 1, error: {} }],
    ["an empty kind", { id: 1, error: { kind: "" } }],
  ])("refuses %s", (_name, value) => {
    const result = decodeReply(value);
    expect(result.ok).toBe(false);
    if (!result.ok) expect(result.error.kind).toBe("malformed");
  });

  it("accepts a result that is null", () => {
    expect(decodeReply({ id: 1, result: null }).ok).toBe(true);
  });
});

describe("decodeHello", () => {
  it("reads protocol, app and engine", () => {
    const info = { protocol: 1, app: "0.1.0", engine: "0.1.0" };
    expect(decodeHello(info)).toEqual({ ok: true, value: info });
  });

  it.each([
    ["no protocol", { app: "a", engine: "e" }],
    ["a fractional protocol", { protocol: 1.5, app: "a", engine: "e" }],
    ["a string app", { protocol: 1, app: 1, engine: "e" }],
    ["no engine", { protocol: 1, app: "a" }],
    ["not an object", "hello"],
  ])("refuses %s", (_name, value) => {
    expect(decodeHello(value).ok).toBe(false);
  });
});
