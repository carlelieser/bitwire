import { describe, expect, it } from "vitest";

import type { SettingsView } from "../engine/rpc.gen";
import { boundsIn, checkDuration, inWords, splitDuration, unitsFor } from "./durations";

const view = (values: Partial<SettingsView>) => ({ "connections.read_timeout": "30s", "connections.stall_after": "10s", ...values }) as SettingsView;

describe("durations", () => {
  it("splits the engine's text into a number and a unit", () => {
    expect(splitDuration("30s")).toEqual({ amount: "30", unit: "s" });
    expect(splitDuration("1h")).toEqual({ amount: "1", unit: "h" });
    expect(splitDuration("abc", "m")).toEqual({ amount: "abc", unit: "m" });
  });

  it("names a length in its largest exact unit", () => {
    expect(inWords(1_000)).toBe("1 second");
    expect(inWords(90_000)).toBe("90 seconds");
    expect(inWords(600_000)).toBe("10 minutes");
    expect(inWords(86_400_000)).toBe("24 hours");
  });

  it("accepts the engine's range for each setting and nothing outside it", () => {
    expect(checkDuration("connections.read_timeout", "5s", view({ "connections.stall_after": "1s" }))).toEqual({ value: "5s" });
    expect(checkDuration("connections.read_timeout", "10m", view({}))).toEqual({ value: "10m" });
    const outside = { problem: "Enter a time from 5 seconds to 10 minutes." };
    expect(checkDuration("connections.read_timeout", "4s", view({}))).toEqual(outside);
    expect(checkDuration("connections.read_timeout", "601s", view({}))).toEqual(outside);
    expect(checkDuration("connections.read_timeout", "2.5s", view({}))).toEqual(outside);
    expect(checkDuration("retry.max_after", "24h", view({}))).toEqual({ value: "24h" });
    expect(checkDuration("retry.max_after", "25h", view({}))).toEqual({ problem: "Enter a time from 1 second to 24 hours." });
    expect(checkDuration("connections.stall_after", "007s", view({}))).toEqual({ value: "7s" });
  });

  it("keeps the stall time shorter than the read timeout, from either side", () => {
    expect(checkDuration("connections.stall_after", "29s", view({}))).toEqual({ value: "29s" });
    expect(checkDuration("connections.stall_after", "30s", view({}))).toEqual({
      problem: "Enter less than 30 seconds, the time after which a silent server is given up on.",
    });
    expect(checkDuration("connections.read_timeout", "11s", view({}))).toEqual({ value: "11s" });
    expect(checkDuration("connections.read_timeout", "10s", view({}))).toEqual({
      problem: "Enter more than 10 seconds, the time after which a connection shows as stalled.",
    });
  });

  it("offers the units the range reaches, and one set elsewhere", () => {
    expect(unitsFor("connections.read_timeout", "s").map((unit) => unit.label)).toEqual(["sec", "min"]);
    expect(unitsFor("retry.max_after", "m").map((unit) => unit.label)).toEqual(["sec", "min", "hr"]);
    expect(unitsFor("connections.stall_after", "ms").map((unit) => unit.value)).toEqual(["ms", "s", "m"]);
  });

  it("bounds the number by the range in the chosen unit", () => {
    expect(boundsIn("connections.read_timeout", "s")).toEqual({ min: 5, max: 600 });
    expect(boundsIn("connections.read_timeout", "m")).toEqual({ min: 1, max: 10 });
    expect(boundsIn("retry.max_after", "h")).toEqual({ min: 1, max: 24 });
  });
});
