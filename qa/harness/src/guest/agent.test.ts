import { afterAll, beforeAll, expect, test } from "vitest";
import { mkdtemp, rm } from "node:fs/promises";
import { createServer, type Server } from "node:net";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { GuestAgent } from "./agent.ts";
import { GuestCommandError } from "./ssh.ts";

type Request = { execute: string; arguments: Record<string, unknown> };

/** A stand-in for qemu-ga: answers guest-sync, guest-exec and guest-exec-status as the real agent does. */
function fakeAgent(path: string, exit: { code: number; out: string; err: string }): Promise<Server> {
  const server = createServer((socket) => {
    socket.write(`${JSON.stringify({ return: "stale reply from an earlier client" })}\n`);
    let buffer = "";
    socket.on("data", (chunk) => {
      buffer += String(chunk);
      for (let newline = buffer.indexOf("\n"); newline >= 0; newline = buffer.indexOf("\n")) {
        const request = JSON.parse(buffer.slice(0, newline)) as Request;
        buffer = buffer.slice(newline + 1);
        socket.write(`${JSON.stringify({ return: answer(request, exit) })}\n`);
      }
    });
  });
  return new Promise((resolve) => server.listen(path, () => resolve(server)));
}

function answer(request: Request, exit: { code: number; out: string; err: string }): unknown {
  if (request.execute === "guest-sync") return request.arguments.id;
  if (request.execute === "guest-exec") return { pid: 7 };
  const encode = (text: string) => Buffer.from(text).toString("base64");
  return { exited: true, exitcode: exit.code, "out-data": encode(exit.out), "err-data": encode(exit.err) };
}

let dir = "";
beforeAll(async () => {
  dir = await mkdtemp(join(tmpdir(), "qga-"));
});
afterAll(() => rm(dir, { recursive: true, force: true }));

test("exec returns the command's output, past a reply left from an earlier client", async () => {
  const path = join(dir, "ok.sock");
  const server = await fakeAgent(path, { code: 0, out: "engine says hi\n", err: "" });
  const output = await new GuestAgent(path, "qa").exec("echo hi");
  server.close();
  expect(output).toBe("engine says hi\n");
});

test("exec throws with the command's stderr when it exits non-zero", async () => {
  const path = join(dir, "fail.sock");
  const server = await fakeAgent(path, { code: 3, out: "", err: "engine unreachable: refused" });
  const failure = await new GuestAgent(path, "qa").exec("python3 rpc.py job.list").catch((error: Error) => error);
  expect(failure).toBeInstanceOf(GuestCommandError);
  expect((failure as Error).message).toMatch(/exit 3: engine unreachable/);
  server.close();
});
