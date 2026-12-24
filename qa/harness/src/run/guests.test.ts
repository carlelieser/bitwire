import { mkdir, mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { describe, expect, it } from "vitest";
import { SharedGuests } from "./guests.ts";

async function host(): Promise<string> {
  const root = await mkdtemp(join(tmpdir(), "qa-guests-"));
  await mkdir(join(root, "vms", "linux"), { recursive: true });
  await mkdir(join(root, "vms", "linux-b"), { recursive: true });
  return root;
}

describe("SharedGuests", () => {
  it("says alone when no other guest ran", async () => {
    const root = await host();
    const a = SharedGuests.forVm(join(root, "vms", "linux"));
    await a.enter("run-a");
    await a.observe();
    expect(a.beside()).toBe("alone");
  });

  it("names the other guest that ran beside, even after it left", async () => {
    const root = await host();
    const a = SharedGuests.forVm(join(root, "vms", "linux"));
    const b = SharedGuests.forVm(join(root, "vms", "linux-b"));
    await a.enter("run-a");
    await b.enter("run-b");
    await a.observe();
    await b.leave(false);
    await a.observe();
    expect(a.beside()).toBe("linux-b");
  });

  it("refuses a run beside one that must be alone", async () => {
    const root = await host();
    const a = SharedGuests.forVm(join(root, "vms", "linux"));
    const b = SharedGuests.forVm(join(root, "vms", "linux-b"));
    await a.enterAlone("run-a", 1_000);
    await expect(b.enter("run-b")).rejects.toThrow(/vm\.lock is held/);
    await a.leave(true);
    await expect(b.enter("run-b")).resolves.toBeUndefined();
  });

  it("does not start a run that must be alone while the other guest runs", async () => {
    const root = await host();
    const a = SharedGuests.forVm(join(root, "vms", "linux"));
    const b = SharedGuests.forVm(join(root, "vms", "linux-b"));
    await b.enter("run-b");
    await expect(a.enterAlone("run-a", 300)).rejects.toThrow();
  });

  it("ignores a marker left by a run whose process is gone", async () => {
    const root = await host();
    await mkdir(join(root, "vm-run"));
    await writeFile(join(root, "vm-run", "linux-b"), "999999999 run-b\n");
    const a = SharedGuests.forVm(join(root, "vms", "linux"));
    await a.enterAlone("run-a", 300);
    await a.observe();
    expect(a.beside()).toBe("alone");
  });

  it("waits for vm.lock held by the other session, and takes it once removed", async () => {
    const root = await host();
    await mkdir(join(root, "vm.lock"));
    const a = SharedGuests.forVm(join(root, "vms", "linux"));
    const entering = a.enterAlone("run-a", 2_000);
    await new Promise((resolve) => setTimeout(resolve, 300));
    await rm(join(root, "vm.lock"), { recursive: true });
    await expect(entering).resolves.toBeUndefined();
  });

  it("gives up when vm.lock stays held past the bound", async () => {
    const root = await host();
    await mkdir(join(root, "vm.lock"));
    await expect(SharedGuests.forVm(join(root, "vms", "linux")).enterAlone("run-a", 300)).rejects.toThrow(/vm\.lock to be free/);
  });
});
