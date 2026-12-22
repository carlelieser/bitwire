import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

const GB = 1_000_000_000;
const PROGRESS_MS = 250;
const FOLDER_SETTLES_MS = 400;

async function open() {
  const user = person();
  const { api, calls } = await fakeApi("low-space");
  const listed = (await api.jobList()).jobs[0] as JobView;
  const job: JobView = { ...listed, totalBytes: 10 * GB, completedBytes: GB };
  const [jobs, setJobs] = createSignal<readonly JobView[]>([job]);
  render(() => <EditSheet api={api} jobs={jobs()} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
  await settleReads();
  const progress = async (completedBytes: number) => {
    setJobs([{ ...job, completedBytes }]);
    await vi.advanceTimersByTimeAsync(PROGRESS_MS);
  };
  const questions = () => calls.filter(([method]) => method === "fs.freeSpace").length;
  return { user, progress, questions };
}

const folder = () => screen.getByLabelText("Folder") as HTMLInputElement;

describe("the editor's free-space check while the download reports progress", () => {
  it("asks once for a typed folder and warns, however often progress arrives", async () => {
    const { user, progress, questions } = await open();

    await user.type(folder(), "/Volumes/Backup");
    for (let step = 2; step < 8; step += 1) {
      await progress(step * 100_000_000);
    }

    expect(questions()).toBe(1);
    expect(screen.getByText("Macintosh HD has 2.0 GB free; this download needs 9.3 GB.")).toBeTruthy();
  });

  it("never asks the disk again for progress alone", async () => {
    const { user, progress, questions } = await open();
    await user.type(folder(), "/Volumes/Backup");
    await vi.advanceTimersByTimeAsync(FOLDER_SETTLES_MS);
    const before = questions();

    for (let step = 2; step < 8; step += 1) {
      await progress(step * 100_000_000);
    }
    await vi.advanceTimersByTimeAsync(FOLDER_SETTLES_MS);

    expect(before).toBe(1);
    expect(questions()).toBe(1);
  });
});
