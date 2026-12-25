import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { PairMember, StartWarning } from "../engine/rpc.gen";
import { pairRefusal, startAlerts } from "./pairs";

const refused = (other: PairMember) =>
  new EngineError({ code: 1104, message: "x", data: { kind: "invalid_input", pair: { keys: ["connections.stall_after", "connections.read_timeout"], other } } });

const READ = { key: "connections.read_timeout", value: "15s" };

describe("a write the engine refused because of the other setting of its pair", () => {
  it.each([
    [{ layer: "stored" }, "This can't be more than Silent server timeout, which is 15s in your settings."],
    [{ layer: "default" }, "This can't be more than Silent server timeout, which is 15s by default."],
    [{ layer: "file", origin: "/etc/bitwire/config.toml" }, "This can't be more than Silent server timeout, which config.toml sets to 15s."],
    [{ layer: "policy" }, "This can't be more than Silent server timeout, which your organization's settings set to 15s."],
    [{ layer: "environment", origin: "BITWIRE_X" }, "This can't be more than Silent server timeout, which Bitwire was started with set to 15s."],
    [{ layer: "flag", origin: "--x" }, "This can't be more than Silent server timeout, which Bitwire was started with set to 15s."],
  ] as const)("words the source %j", (source, words) => {
    expect(pairRefusal(refused({ ...READ, source }), { "connections.stall_after": "20s" })).toBe(words);
  });

  it("says less than when it is the other end that is written", () => {
    const other = { key: "connections.stall_after", value: "20s", source: { layer: "stored" } } as const;

    expect(pairRefusal(refused(other), { "connections.read_timeout": "15s" })).toBe("This can't be less than Show stalled after, which is 20s in your settings.");
  });

  it("calls a setting with no row another setting", () => {
    const other = { key: "retry.cap", value: "5m", source: { layer: "stored" } } as const;

    expect(pairRefusal(refused(other), { "retry.base": "10m" })).toContain("more than another setting, which is 5m in your settings.");
  });

  it("is no refusal of a pair when the engine named none", () => {
    expect(pairRefusal(new Error("no"), {})).toBeUndefined();
  });
});

describe("what a start left out", () => {
  it("names several built-in categories once, in one alert", () => {
    const [alert, ...rest] = startAlerts([{ kind: "builtin_category_set_aside", names: ["Video", "Audio"] }], "categories");

    expect(alert).toBe("Some of your categories have the names of built-in categories (Video, Audio), so Bitwire isn't using those built-ins. Rename yours to use both.");
    expect(rest).toEqual([]);
  });

  it("names the other setting and its value for one key left out", () => {
    const other: PairMember = { key: "connections.read_timeout", value: "15s", source: { layer: "file" } };
    const warning: StartWarning = { kind: "settings_pair_refused", keys: ["connections.stall_after"], other };

    expect(startAlerts([warning], "connections")).toEqual([
      "Your saved Show stalled after doesn't fit with Silent server timeout (15s), so Bitwire isn't using it. Change it so they fit.",
    ]);
  });

  it("calls an other setting with no row another setting, with no value", () => {
    const other: PairMember = { key: "retry.cap", value: "5m", source: { layer: "file" } };
    const warning: StartWarning = { kind: "settings_pair_refused", keys: ["connections.stall_after"], other };

    expect(startAlerts([warning], "connections")).toEqual([
      "Your saved Show stalled after doesn't fit with another setting, so Bitwire isn't using it. Change it so they fit.",
    ]);
  });

  it("is nothing when the start left nothing out", () => {
    expect(startAlerts(undefined, "connections")).toEqual([]);
  });
});
