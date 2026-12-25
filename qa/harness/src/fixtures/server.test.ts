import { mkdtempSync } from "node:fs";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { createHash } from "node:crypto";
import { afterEach, describe, expect, it } from "vitest";
import { fixtureById } from "./catalog.ts";
import { fixtureBytes, fixtureDigest } from "./content.ts";
import { FixtureServer, parseRange } from "./server.ts";

let server: FixtureServer | undefined;

async function startServer(): Promise<string> {
  const dir = mkdtempSync(join(tmpdir(), "qa-fixtures-"));
  server = new FixtureServer(join(dir, "requests.jsonl"));
  const port = await server.listen(0);
  return `http://127.0.0.1:${port}`;
}

afterEach(async () => {
  await server?.close();
  server = undefined;
});

describe("fixture content", () => {
  it("gives the same bytes for a range as for the whole file", () => {
    const whole = fixtureBytes(1, 0, 1000);
    expect(fixtureBytes(1, 37, 501)).toEqual(whole.subarray(37, 501));
  });

  it("digests the bytes it serves", () => {
    const bytes = fixtureBytes(5, 0, 8_000_000);
    expect(fixtureDigest(5, 8_000_000)).toBe(createHash("sha256").update(bytes).digest("hex"));
  });
});

describe("parseRange", () => {
  it("reads an open-ended and a closed range", () => {
    expect(parseRange("bytes=10-", 100)).toEqual({ start: 10, end: 100, partial: true });
    expect(parseRange("bytes=10-19", 100)).toEqual({ start: 10, end: 20, partial: true });
    expect(parseRange(undefined, 100)).toEqual({ start: 0, end: 100, partial: false });
  });
});

describe("fixture server", () => {
  it("answers FX-AUTH with a Basic challenge until its sign-in is sent, and logs the request's headers", async () => {
    const base = await startServer();
    const refused = await fetch(`${base}/auth/basic.bin`, { headers: { "User-Agent": "qa-test" } });
    expect(refused.status).toBe(401);
    expect(refused.headers.get("www-authenticate")).toBe('Basic realm="QA files"');
    expect(server?.records.at(-1)?.headers["user-agent"]).toBe("qa-test");
    const signed = await fetch(`${base}/auth/basic.bin`, { headers: { Authorization: `Basic ${Buffer.from(`qa-user:qa-seed-${6}`).toString("base64")}` } });
    expect(signed.status).toBe(200);
    expect(Buffer.from(await signed.arrayBuffer())).toEqual(fixtureBytes(6, 0, 1_000_000));
  });

  it("serves a range of FX-SMALL with its content range and logs it", async () => {
    const base = await startServer();
    const response = await fetch(`${base}/files/small.bin`, { headers: { Range: "bytes=100-199" } });
    const body = Buffer.from(await response.arrayBuffer());
    expect(response.status).toBe(206);
    expect(response.headers.get("content-range")).toBe("bytes 100-199/1500000");
    expect(body).toEqual(fixtureBytes(fixtureById("FX-SMALL").seed, 100, 200));
    expect(server?.records.at(-1)).toMatchObject({ path: "/files/small.bin", status: 206, bytesSent: 100 });
  });

  it("counts as sent only what a client that stops reading could take", async () => {
    const base = await startServer();
    const response = await fetch(`${base}/flaky/large.bin`);
    const reader = response.body!.getReader();
    await reader.read();
    await reader.cancel();
    await new Promise((resolve) => setTimeout(resolve, 300));
    expect(server?.records.at(-1)?.bytesSent ?? 0).toBeLessThan(20_000_000);
  });

  it("serves FX-503 normally until armed, then answers 503 with Retry-After once", async () => {
    const base = await startServer();
    expect((await fetch(`${base}/busy/small.bin`, { headers: { Range: "bytes=0-0" } })).status).toBe(206);
    server?.armBusy();
    const first = await fetch(`${base}/busy/small.bin`);
    expect(first.status).toBe(503);
    expect(first.headers.get("retry-after")).toBe("30");
    const second = await fetch(`${base}/busy/small.bin`);
    expect(second.status).toBe(200);
  });

  it("paces FX-LARGE across connections, not per connection", async () => {
    const base = await startServer();
    const started = Date.now();
    const ranges = ["bytes=0-999999", "bytes=1000000-1999999"];
    await Promise.all(ranges.map(async (range) => (await fetch(`${base}/files/large.bin`, { headers: { Range: range } })).arrayBuffer()));
    expect(Date.now() - started).toBeGreaterThanOrEqual(450);
  });

  it("cuts FX-500 once 30 % is sent, answers 500 until switched off, then serves it", async () => {
    const base = await startServer();
    const cut = await fetch(`${base}/flaky/large.bin`).then((r) => r.arrayBuffer()).then(() => "whole", () => "cut");
    expect(cut).toBe("cut");
    expect(server?.failingSince).toBeTypeOf("number");
    expect((await fetch(`${base}/flaky/large.bin`, { headers: { Range: "bytes=0-9" } })).status).toBe(500);
    server?.stopFailing();
    expect((await fetch(`${base}/flaky/large.bin`, { headers: { Range: "bytes=0-9" } })).status).toBe(206);
  });

  it("forgets the log and every fault on reset", async () => {
    const base = await startServer();
    server?.armBusy();
    await fetch(`${base}/busy/small.bin`);
    server?.reset();
    expect(server?.records).toEqual([]);
    expect((await fetch(`${base}/busy/small.bin`)).status).toBe(200);
    server?.armBusy();
    expect((await fetch(`${base}/busy/small.bin`)).status).toBe(503);
  });

  it("publishes FX-SIDECAR's digest in its .sha256 file", async () => {
    const base = await startServer();
    const text = await (await fetch(`${base}/sums/file.iso.sha256`)).text();
    expect(text).toBe(`${fixtureDigest(5, 8_000_000)}  file.iso\n`);
  });

  it("sends FX-BADDIGEST a Repr-Digest that does not match its bytes", async () => {
    const base = await startServer();
    const response = await fetch(`${base}/digest/bad.bin`);
    const body = Buffer.from(await response.arrayBuffer());
    const actual = createHash("sha256").update(body).digest("base64");
    expect(response.headers.get("repr-digest")).not.toBe(`sha-256=:${actual}:`);
  });
});
