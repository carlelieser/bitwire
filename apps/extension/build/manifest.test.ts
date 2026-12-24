import { createHash, createPublicKey } from "node:crypto";
import { readFileSync } from "node:fs";
import { describe, expect, it } from "vitest";

import { buildManifest, manifestVersion, parseIds, type ManifestSources } from "./manifest.ts";

const ids = {
  chromium: { dev: "devid", dev_key: "KEY" },
  firefox: { gecko: "bitwire@example" },
};

const sources: ManifestSources = {
  base: { manifest_version: 3, name: "Bitwire" },
  overlay: { background: { service_worker: "background.js" } },
  ids,
  packageVersion: "0.1.0-dev",
};

function readJson(file: string): ManifestSources["base"] {
  return JSON.parse(readFileSync(new URL(`../${file}`, import.meta.url), "utf8"));
}

describe("manifestVersion", () => {
  it("keeps a release version as it is", () => {
    expect(manifestVersion("1.2.3")).toEqual({ version: "1.2.3" });
  });

  it("splits a pre-release into the numeric version and its name", () => {
    expect(manifestVersion("0.1.0-dev")).toEqual({ version: "0.1.0", versionName: "0.1.0-dev" });
  });

  it("refuses a version that is not three numbers", () => {
    expect(() => manifestVersion("1.2")).toThrow(/manifest version.*"1.2"/);
  });
});

describe("buildManifest", () => {
  it("merges the overlay into the base and adds the version", () => {
    const manifest = buildManifest(sources, "firefox");
    expect(manifest.manifest_version).toBe(3);
    expect(manifest.name).toBe("Bitwire");
    expect(manifest.version).toBe("0.1.0");
  });

  it("gives Chromium a service worker, the dev key and the version's name", () => {
    const manifest = buildManifest(sources, "chromium");
    expect(manifest.background).toEqual({ service_worker: "background.js" });
    expect(manifest.key).toBe("KEY");
    expect(manifest.version_name).toBe("0.1.0-dev");
    expect(manifest.browser_specific_settings).toBeUndefined();
  });

  it("gives Firefox background scripts and its gecko id, and no key", () => {
    const firefox = { ...sources, overlay: { background: { scripts: ["background.js"] } } };
    const manifest = buildManifest(firefox, "firefox");
    expect(manifest.background).toEqual({ scripts: ["background.js"] });
    expect(manifest.browser_specific_settings).toEqual({ gecko: { id: "bitwire@example" } });
    expect(manifest.key).toBeUndefined();
    expect(manifest.version_name).toBeUndefined();
  });

  it("lets the overlay's objects add to the base's and its values win", () => {
    const merged = buildManifest(
      { ...sources, base: { name: "A", background: { type: "x" } }, overlay: { name: "B", background: { scripts: [] } } },
      "firefox",
    );
    expect(merged.name).toBe("B");
    expect(merged.background).toEqual({ type: "x", scripts: [] });
  });

  it("does not change its sources", () => {
    const before = JSON.stringify(sources);
    buildManifest(sources, "chromium");
    expect(JSON.stringify(sources)).toBe(before);
  });
});

describe("the manifest files in the repository", () => {
  const files = {
    base: readJson("manifest.base.json"),
    ids: parseIds(readFileSync(new URL("../extension-ids.toml", import.meta.url), "utf8")),
  };

  it("declare no permission yet: nothing built uses one", () => {
    for (const browser of ["chromium", "firefox"] as const) {
      const overlay = readJson(`manifest.${browser}.json`);
      const manifest = buildManifest({ ...files, overlay, packageVersion: "0.1.0-dev" }, browser);
      expect(manifest.manifest_version).toBe(3);
      expect(manifest.permissions).toBeUndefined();
      expect(manifest.host_permissions).toBeUndefined();
      expect(manifest.optional_permissions).toBeUndefined();
    }
  });

  it("start the background with the file the build writes", () => {
    expect(readJson("manifest.chromium.json").background).toEqual({ service_worker: "background.js" });
    expect(readJson("manifest.firefox.json").background).toEqual({ scripts: ["background.js"] });
  });

  it("carry a dev id that is the one the dev key makes", () => {
    const der = createPublicKey({ key: Buffer.from(files.ids.chromium.dev_key, "base64"), format: "der", type: "spki" })
      .export({ format: "der", type: "spki" });
    const digest = createHash("sha256").update(der).digest().subarray(0, 16);
    const id = [...digest].map((byte) => String.fromCharCode(97 + (byte >> 4)) + String.fromCharCode(97 + (byte & 15))).join("");
    expect(files.ids.chromium.dev).toBe(id);
  });
});

describe("parseIds", () => {
  it("reads the chromium and firefox ids", () => {
    const toml = '[chromium]\ndev = "a"\ndev_key = "k"\n[firefox]\ngecko = "g@x"\n';
    expect(parseIds(toml)).toEqual({ chromium: { dev: "a", dev_key: "k" }, firefox: { gecko: "g@x" } });
  });

  it("names the missing field", () => {
    expect(() => parseIds('[chromium]\ndev = "a"\n[firefox]\ngecko = "g"\n')).toThrow(/chromium\.dev_key/);
  });

  it("refuses a field that is not text", () => {
    expect(() => parseIds('[chromium]\ndev = 1\ndev_key = "k"\n[firefox]\ngecko = "g"\n')).toThrow(/chromium\.dev/);
  });
});
