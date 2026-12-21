import { describe, expect, it } from "vitest";

import document from "../../../../api/bitwire-rpc.json";
import { generate, type OpenRpc, propertyName, type Schema, typeOf } from "./codegen";
import committed from "./rpc.gen.ts?raw";
import { EngineApi, type RpcCaller } from "./rpc.gen";

/** Records calls and answers each with `reply`. */
function recorder(reply: unknown): { caller: RpcCaller; calls: unknown[][] } {
  const calls: unknown[][] = [];
  return { calls, caller: { call: (...args: unknown[]) => (calls.push(args), Promise.resolve(reply)) } };
}

describe("rpc.gen.ts", () => {
  it("matches api/bitwire-rpc.json; run `pnpm gen:rpc` after changing the API", () => {
    expect(generate(document as unknown as OpenRpc)).toBe(committed);
  });
});

describe("generate with a flattened enum", () => {
  const entry: Schema = {
    properties: { seq: { type: "integer" } },
    required: ["seq"],
    oneOf: [{ type: "object", properties: { kind: { const: "added" } }, required: ["kind"] }, { type: "object", properties: { kind: { const: "redirected" }, to: { type: "string" } }, required: ["kind", "to"] }],
  };

  it("types an object that also has variants as its fields and one variant", () => {
    const source = generate({ methods: [], "x-notifications": [], components: { schemas: { Entry: entry } } });

    expect(source).toContain("export type Entry = {\n  seq: number;\n} & ({\n  kind: \"added\";\n} | {\n  kind: \"redirected\";\n  to: string;\n});");
  });
});

describe("typeOf", () => {
  it("types the values of a map by their schema", () => {
    const map = { type: "object", additionalProperties: { type: "string" } };

    expect(typeOf(map)).toBe("Record<string, string>");
    expect(typeOf({ type: "object" })).toBe("Record<string, unknown>");
  });
});

describe("EngineApi", () => {
  it("sends each method by its wire name with its params", async () => {
    const { caller, calls } = recorder({ jobs: [] });

    await new EngineApi(caller).jobAdd({ inputs: ["https://example.com/a.iso"] });

    expect(calls).toEqual([["job.add", { inputs: ["https://example.com/a.iso"] }]]);
  });

  it("defaults all-optional params to an empty object", async () => {
    const { caller, calls } = recorder({ jobs: [] });

    await new EngineApi(caller).jobList();

    expect(calls).toEqual([["job.list", {}]]);
  });

  it("calls methods without params with none", async () => {
    const { caller, calls } = recorder({});

    await new EngineApi(caller).engineStatus();

    expect(calls).toEqual([["engine.status"]]);
  });
});

describe("generate", () => {
  it("drops null from optional fields unless null clears them", () => {
    const params = (clearable: boolean) => ({ name: "folder", required: false, schema: { type: ["string", "null"], ...(clearable ? { "x-clearable": true } : {}) } });
    const source = (clearable: boolean) =>
      generate({ methods: [{ name: "a.b", summary: "", params: [params(clearable)], result: { schema: {} } }], "x-notifications": [], components: { schemas: {} } });

    expect(source(false)).toContain("folder?: string;");
    expect(source(true)).toContain("folder?: string | null;");
  });
});

describe("typeOf", () => {
  it("names references and joins enums and nullable types", () => {
    expect(typeOf({ $ref: "#/components/schemas/JobView" })).toBe("JobView");
    expect(typeOf({ enum: ["a", "b"], type: "string" })).toBe('"a" | "b"');
    expect(typeOf({ type: ["integer", "null"] })).toBe("number | null");
    expect(typeOf({ type: "array", items: { anyOf: [{ type: "string" }, { type: "null" }] } })).toBe("(string | null)[]");
  });
});

describe("propertyName", () => {
  it("quotes keys that are not identifiers", () => {
    expect(propertyName("completed_bytes")).toBe("completed_bytes");
    expect(propertyName("connections.per_job")).toBe('"connections.per_job"');
  });
});
