import { describe, expect, it } from "vitest";

import { job } from "../sidebar/fixtures";
import { jobFacts } from "./facts";

describe("jobFacts", () => {
  it("reads the link, the name, and the plugin's own metadata", () => {
    const view = job("j1", { input: "https://github.com/o/r/releases/v1", name: "tool-1.2.TAR.GZ", state: "paused", pausedReason: "input_required", totalBytes: 10, mime: "application/gzip", error: { kind: "http_status", message: "404" } });
    const fields = { adapter: "plugin:dev.example", resources: 2, pluginMeta: { "dev.example": { tag: "v1" }, "dev.other": { secret: "x" } } };
    expect(jobFacts(view, fields, "dev.example")).toEqual({
      state: "paused",
      pausedReason: "input_required",
      host: "github.com",
      scheme: "https",
      ext: "gz",
      mime: "application/gzip",
      size: 10,
      queue: "q1",
      category: "disk_images",
      adapter: "plugin:dev.example",
      error: "http_status",
      resources: 2,
      tags: [],
      meta: { tag: "v1" },
    });
  });

  it("leaves out what is not known", () => {
    const facts = jobFacts(job("j2", { input: "magnet:?xt=urn:btih:abc", name: ".profile" }), {}, "dev.example");
    expect(facts).toEqual({ state: "queued", queue: "q1", category: "disk_images", scheme: "magnet", tags: [], meta: {} });
  });
});
