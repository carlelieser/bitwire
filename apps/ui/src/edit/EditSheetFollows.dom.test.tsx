import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { EVERYTHING_SAVED, NO_OPTIONS } from "../preview/requestJobs";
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

describe("the editor when a field the person changed moves elsewhere", () => {
  async function open() {
    const user = person();
    const { api } = await fakeApi("request-options");
    const job = (await api.jobList()).jobs.find((entry) => entry.name === EVERYTHING_SAVED) as JobView;
    const [jobs, setJobs] = createSignal<readonly JobView[]>([job]);
    const queues = new Map([["q1", "Work"], ["q2", "Night"]]);
    render(() => <EditSheet api={api} jobs={jobs()} queues={queues} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
    await settleReads();
    return { user, job, setJobs };
  }
  const name = () => screen.getByLabelText("Name") as HTMLInputElement;

  it("tells the new value under the field without blocking Save, and only for a field the person touched", async () => {
    const { user, job, setJobs } = await open();
    await user.clear(name());
    await user.type(name(), "mine.bin");
    expect(screen.queryByText(/Changed elsewhere/)).toBeNull();

    setJobs([{ ...job, name: "theirs.bin", directory: "/elsewhere", downloadLimit: 9_000_000, maxConnections: 7 }]);

    expect(screen.getByText("Changed elsewhere to theirs.bin")).toBeTruthy();
    expect(screen.getAllByText(/Changed elsewhere/)).toHaveLength(1);
    expect(name().value).toBe("mine.bin");
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(false);
  });

  it("covers the speed limit and the connections, and goes when the person types the new value", async () => {
    const { user, job, setJobs } = await open();
    await user.clear(screen.getByLabelText("Speed limit, amount"));
    await user.type(screen.getByLabelText("Speed limit, amount"), "1");
    await user.clear(screen.getByRole("spinbutton", { name: "Connections" }));
    await user.type(screen.getByRole("spinbutton", { name: "Connections" }), "3");
    setJobs([{ ...job, downloadLimit: 9_000_000, maxConnections: 7 }]);

    expect(screen.getByText("Changed elsewhere to 9 MB/s")).toBeTruthy();
    expect(screen.getByText("Changed elsewhere to 7")).toBeTruthy();

    await user.clear(screen.getByLabelText("Name"));
    await user.type(screen.getByLabelText("Name"), "x");
    await user.clear(screen.getByLabelText("Speed limit, amount"));
    await user.type(screen.getByLabelText("Speed limit, amount"), "9");

    expect(screen.queryByText("Changed elsewhere to 9 MB/s")).toBeNull();
  });
});

describe("the editor when the job's link moves to another site after a sign-in was typed", () => {
  const SECRET = "pa55-s3cret-w0rd";

  async function open() {
    const user = person();
    const { api, calls } = await fakeApi("request-options");
    const job = (await api.jobList()).jobs.find((entry) => entry.name === NO_OPTIONS) as JobView;
    const [jobs, setJobs] = createSignal<readonly JobView[]>([job]);
    render(() => <EditSheet api={api} jobs={jobs()} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
    await settleReads();
    await user.click(screen.getByRole("button", { name: /Advanced/ }));
    await user.type(screen.getByLabelText("User name"), "ann");
    fireEvent.input(screen.getByLabelText("Password"), { target: { value: SECRET } });
    return { user, calls, job, setJobs };
  }

  const updates = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.update");
  const save = () => screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;

  it("says so, does not send the sign-in to the new site, and sends it once typed again", async () => {
    const { user, calls, job, setJobs } = await open();
    expect(save().disabled).toBe(false);

    setJobs([{ ...job, input: "https://mirror.example/other.iso" }]);

    expect(screen.getByText("The link changed to https://mirror.example. Type the sign-in again to send it there.")).toBeTruthy();
    expect(save().disabled).toBe(true);
    await user.keyboard("{Enter}");
    expect(updates(calls)).toEqual([]);

    fireEvent.input(screen.getByLabelText("Password"), { target: { value: `${SECRET}!` } });
    expect(screen.queryByText(/The link changed to/)).toBeNull();
    await user.click(save());
    await settleReads();
    expect(updates(calls)).toEqual([["job.update", { id: job.id, credentials: { scheme: "password", userName: "ann", password: `${SECRET}!` } }]]);
  });

  it("says nothing while the link keeps its site, whatever else of it changed", async () => {
    const { job, setJobs } = await open();

    setJobs([{ ...job, input: `${new URL(job.input).origin}/renamed.iso` }]);

    expect(screen.queryByText(/The link changed to/)).toBeNull();
    expect(save().disabled).toBe(false);
  });
});
