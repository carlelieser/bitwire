import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { EVERYTHING_SAVED } from "../preview/requestJobs";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

const amount = () => screen.getByLabelText("Speed limit, amount") as HTMLInputElement;

describe("the editor while the job changes elsewhere", () => {
  it("shows the new limit until the person types one, and then keeps theirs", async () => {
    const user = person();
    const { api } = await fakeApi("request-options");
    const job = (await api.jobList()).jobs.find((entry) => entry.name === EVERYTHING_SAVED) as JobView;
    const [jobs, setJobs] = createSignal<readonly JobView[]>([job]);
    render(() => <EditSheet api={api} jobs={jobs()} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
    await settleReads();
    expect(amount().value).toBe("2.5");

    setJobs([{ ...job, downloadLimit: 4_000_000 }]);
    expect(amount().value).toBe("4");
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(true);

    await user.clear(amount());
    await user.type(amount(), "1");
    setJobs([{ ...job, downloadLimit: 7_000_000 }]);

    expect(amount().value).toBe("1");
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(false);
  });
});

describe("the editor when its job is removed", () => {
  it("says so and keeps Save disabled, however the person edits", async () => {
    const user = person();
    const { api, calls } = await fakeApi("request-options");
    const job = (await api.jobList()).jobs.find((entry) => entry.name === EVERYTHING_SAVED) as JobView;
    const [removed, setRemoved] = createSignal<readonly string[]>([]);
    render(() => <EditSheet api={api} jobs={[job]} removed={removed()} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
    await settleReads();
    expect(screen.queryByText("This download was removed, so there is nothing to save.")).toBeNull();

    setRemoved([job.id]);
    await user.clear(screen.getByLabelText("Name"));
    await user.type(screen.getByLabelText("Name"), "other.bin{Enter}");

    expect(screen.getByText("This download was removed, so there is nothing to save.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(true);
    expect(calls.filter(([method]) => method === "job.update")).toEqual([]);
  });
});
