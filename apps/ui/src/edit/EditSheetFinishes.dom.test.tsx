import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { fakeApi } from "../request/fakeApi";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { person, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

const NOTICE = "This download finished; only its category can change.";

async function open() {
  const { api, calls, transport } = await fakeApi("category-field");
  const job = (await api.jobList()).jobs.find((entry) => entry.name === "season-one.mkv") as JobView;
  const [jobs, setJobs] = createSignal<readonly JobView[]>([job]);
  render(() => (
    <LiveCategoriesWindow api={api} transport={transport}>
      <EditSheet api={api} jobs={jobs()} queues={new Map()} sizeBase={1000} chooseFolder={async () => null} onClose={() => undefined} />
    </LiveCategoriesWindow>
  ));
  await settleReads();
  return { calls, job, finish: () => setJobs([{ ...job, state: "complete" }]), user: person() };
}

const updates = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.update").map(([, params]) => params);

describe("the editor when its job finishes while it is open", () => {
  it("says so, shows only the category, and saves it though a field it no longer shows was left invalid", async () => {
    const { calls, finish, job, user } = await open();
    expect(screen.queryByText(NOTICE)).toBeNull();
    await user.clear(screen.getByLabelText("Name"));
    expect(screen.getByText("Enter a name.")).toBeTruthy();

    finish();
    await settleReads();

    expect(screen.getByText(NOTICE)).toBeTruthy();
    for (const label of ["Name", "Folder", "Queue", "Checksum"]) {
      expect(screen.queryByLabelText(label), label).toBeNull();
    }
    await user.click(screen.getByRole("button", { name: /^Category/ }));
    await user.click(screen.getByRole("option", { name: "Archives" }));
    await user.click(screen.getByRole("button", { name: "Save" }));
    await settleReads();

    expect(updates(calls)).toEqual([{ id: job.id, category: "archives" }]);
  });

  it("goes back to the category the job has, as the name typed is no longer applied", async () => {
    const { finish, user } = await open();
    await user.clear(screen.getByLabelText("Name"));
    await user.type(screen.getByLabelText("Name"), "season.pdf");
    expect(screen.getByRole("button", { name: /^Category/ }).textContent).toBe("Automatic (Documents)");

    finish();
    await settleReads();

    expect(screen.getByRole("button", { name: /^Category/ }).textContent).toBe("Automatic (Anime)");
  });
});
