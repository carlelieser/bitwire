import { describe, expect, it } from "vitest";

import { ToastQueue } from "../components/toasts";
import type { Shell } from "../shell";
import { fileRunner } from "./runners";

function shellThat(answer: (id: string) => Promise<void>): { shell: Shell; calls: string[] } {
  const calls: string[] = [];
  const record = (kind: string) => (id: string) => {
    calls.push(`${kind} ${id}`);
    return answer(id);
  };
  const shell = { openJobFile: record("open"), revealJobFile: record("reveal") } as unknown as Shell;
  return { shell, calls };
}

describe("fileRunner", () => {
  it("opens and reveals through the shell, one call per job", async () => {
    const { shell, calls } = shellThat(() => Promise.resolve());
    const queue = new ToastQueue();
    await fileRunner(shell, queue)("open", ["a", "b"]);
    await fileRunner(shell, queue)("reveal", ["c"]);

    expect(calls).toEqual(["open a", "open b", "reveal c"]);
    expect(queue.items).toEqual([]);
  });

  it("names the reason when the one file cannot be opened", async () => {
    const { shell } = shellThat(() => Promise.reject(new Error('"a.zip" was moved or deleted.')));
    const queue = new ToastQueue();
    await fileRunner(shell, queue)("open", ["a"]);

    expect(queue.items.map((toast) => toast.message)).toEqual(['Bitwire couldn\'t open the file: "a.zip" was moved or deleted.']);
  });

  it("counts the failures when several files are revealed", async () => {
    const { shell } = shellThat((id) => (id === "b" ? Promise.resolve() : Promise.reject("gone")));
    const queue = new ToastQueue();
    await fileRunner(shell, queue)("reveal", ["a", "b", "c"]);

    expect(queue.items.map((toast) => toast.message)).toEqual(["Bitwire couldn't reveal 2 of 3 files: gone"]);
  });
});
