import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { plain } from "../i18n";
import type { SettingsPatchParams } from "../engine/rpc.gen";
import { READ_ONLY_KEYS, SETTING_DEFAULTS } from "../preview/settings";
import { describeRefusal, describeSetupRefusal } from "./engine";
import { SETTING_KEYS, settingLabel, withoutKeys } from "./settingKeys";

const refusal = (key: string, shape: "path" | "field" | "none") => {
  const data = shape === "none" ? ({ kind: "invalid_input" } as const) : ({ kind: "invalid_input", [shape]: key } as const);
  return new EngineError({ code: 1104, message: `${key} cannot be that`, data });
};

describe("every setting the engine keeps", () => {
  it("is listed, so a new one cannot be added without saying whether Settings shows it", () => {
    const settable = Object.keys(SETTING_DEFAULTS).filter((key) => !READ_ONLY_KEYS.has(key));
    expect([...SETTING_KEYS].sort()).toEqual(settable.sort());
  });

  it.each(SETTING_KEYS)("%s: a refusal of it names no key, however the engine points at it", (key) => {
    const changes = { [key]: null } as unknown as SettingsPatchParams;
    for (const shape of ["path", "field", "none"] as const) {
      const text = plain(describeRefusal(refusal(key, shape), changes));
      expect(text, `${shape}`).not.toContain(key);
      expect(text, `${shape}`).not.toMatch(/\b[a-z]+\.[a-z_]+\b(?= )/);
      const label = settingLabel(key);
      if (key === "storage.default_dir" && shape === "field") {
        expect(text).toBe("Bitwire couldn't use that folder: cannot be that.");
      } else if (label !== undefined) {
        expect(text).toBe(`Bitwire couldn't save ${label}: cannot be that.`);
      } else {
        expect(text).toBe("Bitwire couldn't save a setting: cannot be that.");
      }
      expect(describeSetupRefusal(refusal(key, shape), changes).text).not.toContain(key);
    }
  });
});

describe("describeSetupRefusal's setting", () => {
  it("names a labelled setting, however the engine points at it", () => {
    for (const shape of ["path", "field", "none"] as const) {
      expect(describeSetupRefusal(refusal("connections.per_job", shape), { "connections.per_job": 99 }).setting).toBe("Per download");
    }
  });

  it("leaves a setting with no label unnamed", () => {
    expect(describeSetupRefusal(refusal("retry.base", "path"), { "retry.base": "10m" }).setting).toBeUndefined();
  });
});

describe("the engine's reason without keys", () => {
  it("drops a key, a category's place in a list, and the closing period", () => {
    expect(withoutKeys("categories.user[2].folder is not an existing folder.")).toBe("is not an existing folder");
  });

  it("names the other setting of a reason by its label, and as another setting when it has none", () => {
    expect(withoutKeys("connections.per_job must not exceed connections.per_host")).toBe("must not exceed Per server");
    expect(withoutKeys("retry.base is longer than retry.cap (10m from your settings)")).toBe("is longer than another setting (10m from your settings)");
  });
});

describe("a refusal that names two settings", () => {
  it("reads as one sentence, the refused setting as its subject and the other by its label", () => {
    const data = { kind: "invalid_input", path: "connections.per_job" } as const;
    const error = new EngineError({ code: 1104, message: "connections.per_job must not exceed connections.per_host", data });

    expect(plain(describeRefusal(error, { "connections.per_job": 99 }))).toBe("Bitwire couldn't save Per download: must not exceed Per server.");
  });

  it("names a setting with no label as another setting, and as a setting when it is the subject", () => {
    const data = { kind: "invalid_input", path: "retry.base" } as const;
    const error = new EngineError({ code: 1104, message: "retry.base is longer than retry.cap", data });

    expect(plain(describeRefusal(error, { "retry.base": "10m" }))).toBe("Bitwire couldn't save a setting: is longer than another setting.");
  });
});

describe("a refusal of a value", () => {
  it("shows the field's own message, never the key: a number reads as its range", () => {
    const data = { kind: "invalid_input", path: "connections.per_job", allowed: { name: "wholeNumber", min: 1, max: 32 } } as const;
    const error = new EngineError({ code: 1104, message: "connections.per_job must be from 1 to 32", data });

    expect(describeRefusal(error, { "connections.per_job": 99 })).toBe("Enter a whole number from 1 to 32.");
  });

  it("says a full disk under Bitwire's data by the setting and asks to free some space", () => {
    const data = { kind: "storage", storage: "no_space", volume: "Macintosh HD" } as const;
    const error = new EngineError({ code: 1301, message: "Macintosh HD, where Bitwire keeps its data, is full", data });
    const label = settingLabel("connections.per_job");

    expect(describeRefusal(error, { "connections.per_job": 4 })).toBe(
      `Bitwire couldn't save ${label}: Macintosh HD, where Bitwire keeps its data, is full. Free some space, then try again.`,
    );
  });
});
