import { createRoot, createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { EVERYTHING_SAVED } from "../preview/requestJobs";
import { type Call, fakeApi } from "../request/fakeApi";
import { createEditForm } from "./form";

const updates = (calls: Call[]) => calls.filter(([method]) => method === "job.update").map(([, params]) => params);

/** The editor on a job whose limit is 2.5 MB/s and connections 6, and the job as another window changes it. */
async function open() {
  const { api, calls } = await fakeApi("request-options");
  const job = (await api.jobList()).jobs.find((entry) => entry.name === EVERYTHING_SAVED) as JobView;
  const [current, change] = createSignal<readonly JobView[]>([job]);
  const form = createRoot(() => createEditForm(api, current, () => undefined));
  await Promise.resolve();
  await Promise.resolve();
  const elsewhere = (replacement: JobView) => change([replacement]);
  return { form, calls, job, elsewhere };
}

describe("a job that changes while the editor is open", () => {
  it("shows the new limit and connections in the fields the person has not touched", async () => {
    const { form, job, elsewhere } = await open();
    expect(form.request.draft()).toMatchObject({ connections: "6", downloadLimit: { isOn: true, amount: "2.5", unit: "MB" } });

    elsewhere({ ...job, maxConnections: 8, downloadLimit: 4_000_000 });

    expect(form.request.draft()).toMatchObject({ connections: "8", downloadLimit: { isOn: true, amount: "4", unit: "MB" } });
    expect(form.canSave()).toBe(false);
  });

  it("follows a limit that was taken off, and one that was set on a job with none", async () => {
    const { form, job, elsewhere } = await open();

    const { downloadLimit: _removed, ...unlimited } = job;
    elsewhere(unlimited);
    expect(form.request.draft().downloadLimit.isOn).toBe(false);

    elsewhere({ ...job, downloadLimit: 500_000 });
    expect(form.request.draft().downloadLimit).toEqual({ isOn: true, amount: "500", unit: "KB" });
  });

  it("keeps the text of a field the person has changed, and saves it against the job as it is now", async () => {
    const { form, calls, job, elsewhere } = await open();
    form.request.change({ connections: "3", downloadLimit: { isOn: true, amount: "1", unit: "MB" } });

    elsewhere({ ...job, maxConnections: 8, downloadLimit: 4_000_000 });
    expect(form.request.draft()).toMatchObject({ connections: "3", downloadLimit: { amount: "1" } });
    await form.submit();

    expect(updates(calls)).toEqual([{ id: job.id, maxConnections: 3, downloadLimit: 1_000_000 }]);
  });

  it("sends nothing for a value the job came to have in the meantime, and sends what is still different", async () => {
    const { form, calls, job, elsewhere } = await open();
    form.request.change({ connections: "8", downloadLimit: { isOn: true, amount: "3", unit: "MB" } });

    elsewhere({ ...job, maxConnections: 8 });
    await form.submit();

    expect(updates(calls)).toEqual([{ id: job.id, downloadLimit: 3_000_000 }]);
  });

  it("takes a field typed back to what is saved as untouched, so it follows the job again", async () => {
    const { form, job, elsewhere } = await open();
    form.request.change({ connections: "3" });
    form.request.change({ connections: "6" });

    elsewhere({ ...job, maxConnections: 9 });

    expect(form.request.draft().connections).toBe("9");
  });

  it("does the same for the name, folder, and queue", async () => {
    const { form, calls, job, elsewhere } = await open();
    form.set("name", "mine.iso");

    elsewhere({ ...job, name: "theirs.iso", directory: "/elsewhere", queue: "q-other" });

    expect([form.value("name"), form.value("folder"), form.value("queue")]).toEqual(["mine.iso", "/elsewhere", "q-other"]);
    await form.submit();
    expect(updates(calls)).toEqual([{ id: job.id, name: "mine.iso" }]);
  });
});

describe("a touched field whose value moves elsewhere", () => {
  it("names the queue and the checksum the job has now, until the person types it or puts the field back", async () => {
    const { form, job, elsewhere } = await open();
    form.set("queue", "q-mine");
    form.set("checksum", "sha256:aa");
    expect([form.moved("queue"), form.moved("checksum")]).toEqual([undefined, undefined]);

    elsewhere({ ...job, queue: "q-theirs", checksums: [{ origin: "user", algorithm: "sha256", expected: "bb" } as never] });
    expect([form.moved("queue"), form.moved("checksum")]).toEqual(["q-theirs", "sha256:bb"]);

    form.set("queue", "q-theirs");
    form.set("checksum", "sha256:bb");
    expect([form.moved("queue"), form.moved("checksum")]).toEqual([undefined, undefined]);
  });

  it("says nothing of a field the person left alone, or of options that are not the limit or connections", async () => {
    const { form, job, elsewhere } = await open();
    form.request.change({ userAgent: "Mine/1" });

    elsewhere({ ...job, name: "renamed.bin", maxConnections: 9 });

    expect([form.moved("name"), form.request.moved("connections"), form.request.moved("downloadLimit")]).toEqual([undefined, undefined, undefined]);
  });
});
