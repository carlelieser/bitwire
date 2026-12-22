import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import type { RequestParams } from "../engine/rpc.gen";
import { FakeEngine } from "./engine";
import { SCENARIOS } from "./scenario";

const NOW = 1_800_000_000;
const LINK = "https://files.example/a.iso";

const engine = () => new FakeEngine(SCENARIOS["request-options"], NOW);

async function refusal(run: () => Promise<unknown>): Promise<EngineError> {
  const error = await run().then(
    () => undefined,
    (failure: unknown) => failure,
  );
  expect(error).toBeInstanceOf(EngineError);
  return error as EngineError;
}

describe("the fake engine's checks", () => {
  const options = (more: RequestParams): RequestParams => more;
  const rows: [string, RequestParams, string, string][] = [
    ["a header name that is not a token", options({ headers: [{ name: "Bad Name", value: "x" }] }), "headers", "a header name may hold only letters, digits, and !#$%&'*+-.^_`|~"],
    ["a header with an option of its own", options({ headers: [{ name: "cookie", value: "a=1" }] }), "headers", "the cookie header is set with the cookies option"],
    ["a header Bitwire sets", options({ headers: [{ name: "Range", value: "bytes=0-" }] }), "headers", "the Range header is set by Bitwire"],
    ["a conditional header", options({ headers: [{ name: "If-Match", value: "*" }] }), "headers", "the If-Match header makes the request conditional, which a download cannot use"],
    ["a value that is not printable ASCII", options({ headers: [{ name: "X-A", value: "caf\u00e9" }] }), "headers", "the X-A header may hold only printable ASCII characters"],
    ["a value over 8 KiB", options({ headers: [{ name: "X-A", value: "a".repeat(8193) }] }), "headers", "the X-A header may hold at most 8 KiB"],
    ["more than 64 headers", options({ headers: Array.from({ length: 65 }, (_, index) => ({ name: `X-${index}`, value: "v" })) }), "headers", "at most 64 headers may be set"],
    ["more than 64 KiB in all", options({ headers: Array.from({ length: 9 }, (_, index) => ({ name: `X-${index}`, value: "a".repeat(8000) })) }), "headers", "the request options may hold at most 64 KiB in all"],
    ["empty cookies", options({ cookies: "  " }), "cookies", "cookies must not be empty"],
    ["an empty user agent", options({ userAgent: "" }), "userAgent", "the user agent must not be empty"],
    ["a referrer that is not a URL", options({ referrer: "not a url" }), "referrer", "the referrer is not a URL"],
    ["a referrer with credentials", options({ referrer: "https://u:p@a.example/" }), "referrer", "the referrer must not hold a user name or password"],
  ];

  it.each(rows)("refuses %s, naming the field and quoting no value", async (_what, params, field, message) => {
    const error = await refusal(() => engine().jobProbe({ input: LINK, options: params }));

    expect(error.code).toBe(1104);
    expect(error.data).toEqual({ kind: "invalid_input", field });
    expect(error.message).toBe(message);
  });

  it("refuses the same options on job.add before it adds anything", async () => {
    const fake = engine();
    const before = (await fake.jobList()).jobs.length;

    await refusal(() => fake.jobAdd({ inputs: [LINK], options: { userAgent: "" } }));

    expect((await fake.jobList()).jobs).toHaveLength(before);
  });

  it("refuses a connection count outside 1 to 32 on add and update", async () => {
    const fake = engine();
    const [job] = (await fake.jobList()).jobs;

    expect((await refusal(() => fake.jobAdd({ inputs: [LINK], options: { maxConnections: 33 } }))).data).toEqual({ kind: "invalid_input", field: "maxConnections" });
    expect((await refusal(() => fake.jobUpdate({ id: job?.id ?? "", maxConnections: 0 }))).data).toEqual({ kind: "invalid_input", field: "maxConnections" });
  });

  it("checks every change of an update before it applies any", async () => {
    const fake = engine();
    const job = (await fake.jobList()).jobs.find((entry) => entry.name === "options-none.iso");

    await refusal(() => fake.jobUpdate({ id: job?.id ?? "", userAgent: "Agent/2", referrer: "ftp://a.example/" }));

    expect((await fake.jobGet({ id: job?.id ?? "", include: ["request"] })).request).toEqual({});
  });
});

describe("the fake engine's probe", () => {
  it("answers 403 for a link that needs a cookie, until a cookie is sent", async () => {
    const fake = engine();
    const walled = "https://files.example/needs-cookie.iso";

    const error = await refusal(() => fake.jobProbe({ input: walled }));
    expect(error.data).toMatchObject({ error: { kind: "no_source", status: 403 } });

    expect((await fake.jobProbe({ input: walled, options: { cookies: "a=1" } })).hasRanges).toBe(true);
  });
});

describe("what the fake engine reports back", () => {
  it("reports names, counts, and a referrer without its query, and never a value", async () => {
    const fake = engine();
    const secrets = { headers: [{ name: "Authorization", value: "Bearer t0k3n" }], cookies: "session=s3cr3t; theme=dark", referrer: "https://a.example/page?sig=qu3ry#frag" };

    const added = await fake.jobAdd({ inputs: [LINK], options: { ...secrets, userAgent: "Agent/1", maxConnections: 3 } });
    const id = added.jobs[0]?.id ?? "";
    const view = await fake.jobGet({ id, include: ["request", "segments"] });

    expect(view.request).toEqual({ headerNames: ["Authorization"], cookies: { count: 2, names: ["session", "theme"] }, userAgent: "Agent/1", referrer: "https://a.example/page" });
    expect(view.maxConnections).toBe(3);
    const everything = JSON.stringify([added, view, await fake.jobList(), await fake.jobGet({ id })]);
    expect(everything).not.toMatch(/t0k3n|s3cr3t|qu3ry/);
  });

  it("replaces headers whole, replaces or removes the rest, and leaves what the update does not name", async () => {
    const fake = engine();
    const job = (await fake.jobList()).jobs.find((entry) => entry.name === "options-all-saved.iso");
    const id = job?.id ?? "";

    await fake.jobUpdate({ id, headers: [{ name: "X-New", value: "v" }], cookies: null, userAgent: "Agent/9", maxConnections: null });

    expect((await fake.jobGet({ id, include: ["request"] })).request).toEqual({ headerNames: ["X-New"], userAgent: "Agent/9", referrer: "https://example.com/downloads" });
    expect((await fake.jobGet({ id })).maxConnections).toBeUndefined();

    await fake.jobUpdate({ id, headers: [] });
    expect((await fake.jobGet({ id, include: ["request"] })).request?.headerNames).toBeUndefined();
  });
});
