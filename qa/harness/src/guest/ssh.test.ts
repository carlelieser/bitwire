import { afterAll, beforeAll, expect, test } from "vitest";
import { chmod, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { Guest, GuestCommandError } from "./ssh.ts";

/** A stand-in for ssh on PATH: a guest command that never returns, like a shell frozen by `kill -STOP 0`. */
const HANGING_SSH = "#!/bin/sh\nexec sleep 30\n";

let dir = "";
let path = "";
beforeAll(async () => {
  dir = await mkdtemp(join(tmpdir(), "qa-ssh-"));
  await writeFile(join(dir, "ssh"), HANGING_SSH);
  await chmod(join(dir, "ssh"), 0o755);
  path = process.env.PATH ?? "";
  process.env.PATH = `${dir}:${path}`;
});
afterAll(async () => {
  process.env.PATH = path;
  await rm(dir, { recursive: true, force: true });
});

test("exec stops a guest command that outlasts its bound and says so", async () => {
  const guest = new Guest({ user: "qa", keyPath: "/dev/null", appPath: "/home/qa/app/bitwire-desktop", downloadsDir: "/home/qa/Downloads" }, 2222);
  const started = Date.now();
  const failure = await guest.exec("kill -STOP 0", 300).catch((error: Error) => error);
  expect(failure).toBeInstanceOf(GuestCommandError);
  expect((failure as Error).message).toContain("still running after 300 ms");
  expect(Date.now() - started).toBeLessThan(5_000);
});
