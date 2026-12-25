import { describe, expect, it } from "vitest";

import { EngineError, LinkError } from "../../engine/errors";
import { plain } from "../../i18n";
import type { ErrorData, SettingsPatchParams } from "../../engine/rpc.gen";
import { proxyRefusal as typedRefusal } from "./refusal";

/** The row and the words of the refusal, which the cases below are about. */
const proxyRefusal = (error: unknown, changes: SettingsPatchParams) => {
  const { field, text } = typedRefusal(error, changes);
  return { field, text: plain(text) };
};

describe("a proxy change's refusal, typed", () => {
  it("is unknown, with P-122's words and a retry, when the connection closed before the engine answered", () => {
    const lost = new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" });

    expect(typedRefusal(lost, { "proxy.manual.host": "proxy.example" })).toMatchObject({ field: "host", isUnknown: true, canRetry: true });
  });

  it("can be retried when the engine is away, and not when the engine judged the value", () => {
    const judged = new EngineError({ code: 1104, message: "no", data: { kind: "invalid_input", field: "proxy.manual.port" } });

    expect(typedRefusal(new LinkError({ kind: "notConnected" }), { "proxy.mode": "none" })).toMatchObject({ isUnknown: false, canRetry: true });
    expect(typedRefusal(judged, { "proxy.manual.port": 25 })).toMatchObject({ isUnknown: false, canRetry: false });
  });
});

const refusedWith = (data: ErrorData, text = "the engine's own words"): EngineError => new EngineError({ code: 1104, message: text, data });
const MISSING_PORT_TEXT = "Enter a port from 1 to 65535.";
const BLOCKED_PORT_TEXT = "That port can't be used for a proxy. Enter another port.";
const HOST_TEXT = "Enter a host name or address, such as proxy.example.com.";

describe("a refused proxy change", () => {
  it("under Host when the engine names the host", () => {
    const error = refusedWith({ kind: "invalid_input", field: "proxy.manual.host" }, "proxy.mode is manual without proxy.manual.host");

    expect(proxyRefusal(error, { "proxy.mode": "manual" })).toEqual({ field: "host", text: HOST_TEXT });
    expect(proxyRefusal(error, { "proxy.manual.port": 8080, "proxy.mode": "manual" })).toEqual({ field: "host", text: HOST_TEXT });
  });

  it("under Port, reading a blocked port when the change held a port and a missing one when it did not", () => {
    const error = refusedWith({ kind: "invalid_input", field: "proxy.manual.port" }, "proxy.manual.port is on the blocked-port list");

    expect(proxyRefusal(error, { "proxy.manual.port": 6000 })).toEqual({ field: "port", text: BLOCKED_PORT_TEXT });
    expect(proxyRefusal(error, { "proxy.manual.host": "proxy.example", "proxy.manual.port": 25, "proxy.mode": "manual" })).toEqual({ field: "port", text: BLOCKED_PORT_TEXT });
    expect(proxyRefusal(error, { "proxy.mode": "manual" })).toEqual({ field: "port", text: MISSING_PORT_TEXT });
    expect(proxyRefusal(error, { "proxy.manual.host": "proxy.example", "proxy.mode": "manual" })).toEqual({ field: "port", text: MISSING_PORT_TEXT });
  });

  it("under Port as the range when the engine says the number is outside what the setting allows", () => {
    const data = { kind: "invalid_input", path: "proxy.manual.port", allowed: { name: "wholeNumber", min: 1, max: 65_535 } } as const;

    expect(proxyRefusal(refusedWith(data), { "proxy.manual.port": 70_000 })).toEqual({ field: "port", text: MISSING_PORT_TEXT });
  });

  it("under Host for a host with no field, which the engine refuses as a plain invalid input", () => {
    const error = refusedWith({ kind: "invalid_input" }, "proxy.manual.host is not a host name or IP address");

    expect(proxyRefusal(error, { "proxy.manual.host": "bad!host" })).toEqual({ field: "host", text: HOST_TEXT });
  });

  it("with the section's generic sentence for anything else, the row's label and the engine's reason without a key", () => {
    const bypass = refusedWith({ kind: "invalid_input" }, "proxy.bypass entry 2 is not a host, a *.domain, an address, or an address range");
    const mode = refusedWith({ kind: "invalid_input" }, "proxy.mode must be one of system, manual, none");

    expect(proxyRefusal(bypass, { "proxy.bypass": ["a.example", "b!"] })).toEqual({
      field: "bypass",
      text: `Bitwire couldn't save Bypass: entry 2 is not a host, a *.domain, an address, or an address range.`,
    });
    expect(proxyRefusal(mode, { "proxy.mode": "none" })).toEqual({ field: "mode", text: `Bitwire couldn't save Mode: must be one of system, manual, none.` });
    expect(proxyRefusal(new Error("The engine connection closed: broken pipe."), { "proxy.remote_dns": false })).toEqual({
      field: "remoteDns",
      text: `Bitwire couldn't save Resolve DNS through proxy: The engine connection closed: broken pipe.`,
    });
  });

  it("never shows a key of any setting, whichever refusal it is", () => {
    const changes: SettingsPatchParams[] = [{ "proxy.mode": "manual" }, { "proxy.manual.type": "socks5" }, { "proxy.bypass": ["x"] }, { "proxy.manual.host": "h" }];
    const message = "proxy.mode is manual without proxy.manual.host (proxy.mode from stored, proxy.manual.host from default)";
    for (const change of changes) {
      expect(proxyRefusal(refusedWith({ kind: "invalid_input" }, message), change).text).not.toMatch(/proxy\.(mode|manual|bypass|remote_dns)/);
    }
  });

  it("from the layer when the engine says a variable, a flag, or the policy fixes the key", () => {
    const data = { kind: "invalid_input", locked: { key: "proxy.mode", layer: "policy" } } as const;

    expect(proxyRefusal(refusedWith(data), { "proxy.mode": "none" })).toEqual({ field: "mode", text: "Set by your organization's policy." });
  });
});
