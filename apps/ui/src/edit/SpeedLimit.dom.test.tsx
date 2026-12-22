import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { EngineError } from "../engine/errors";
import type { JobView } from "../engine/rpc.gen";
import { EVERYTHING_SAVED, RUNNING } from "../preview/requestJobs";
import { fakeApi, type Intercept } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

async function open(name: string, intercept?: Intercept) {
  const { api, calls } = await fakeApi("request-options", intercept);
  const job = (await api.jobList()).jobs.find((entry) => entry.name === name) as JobView;
  const onClose = vi.fn();
  render(() => <EditSheet api={api} jobs={[job]} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={onClose} />);
  await settleReads();
  return { user: person(), api, calls, job, onClose };
}

const amount = () => screen.getByLabelText("Speed limit, amount") as HTMLInputElement;
const toggle = () => screen.getByRole("switch", { name: "Speed limit" });
const save = () => screen.getByRole("button", { name: "Save" }) as HTMLButtonElement;
const updates = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.update").map(([, params]) => params);

async function type(user: ReturnType<typeof person>, text: string) {
  await user.clear(amount());
  await user.type(amount(), text);
}

describe("the editor's speed limit", () => {
  it("shows the job's own limit, which Save leaves alone until it is changed", async () => {
    const { user, calls } = await open(EVERYTHING_SAVED);

    expect(toggle().getAttribute("aria-checked")).toBe("true");
    expect([amount().value, screen.getByRole("button", { name: "Speed limit, unit MB/s" }).textContent]).toEqual(["2.5", "MB/s"]);
    expect(save().disabled).toBe(true);

    await type(user, "3");
    await user.click(save());
    await settleReads();

    expect(updates(calls)).toEqual([{ id: expect.any(String), downloadLimit: 3_000_000 }]);
  });

  it("clears the limit with null when switched off, and a job with none shows it off", async () => {
    const { user, calls, api, job } = await open(EVERYTHING_SAVED);

    await user.click(toggle());
    expect(screen.getByText("No limit of its own")).toBeTruthy();
    await user.click(save());
    await settleReads();

    expect(updates(calls)).toEqual([{ id: job.id, downloadLimit: null }]);
    expect((await api.jobGet({ id: job.id })).downloadLimit).toBeUndefined();
  });

  it("changes a running download's limit in the same save, with no note that it waits for a restart beside the field", async () => {
    const { user, calls, api, job } = await open(RUNNING);
    expect(amount().value).toBe("750");

    await type(user, "900");
    await user.keyboard("{Enter}");
    await settleReads();

    expect(updates(calls)).toEqual([{ id: job.id, downloadLimit: 900_000 }]);
    expect((await api.jobGet({ id: job.id })).downloadLimit).toBe(900_000);
    expect(amount().closest(".bw-field")?.textContent).not.toMatch(/pause and resume/);
  });

  it("keeps a number typed before the job's saved options finished loading", async () => {
    const { api } = await fakeApi("request-options");
    const job = (await api.jobList()).jobs.find((entry) => entry.name === EVERYTHING_SAVED) as JobView;
    render(() => <EditSheet api={api} jobs={[job]} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);

    fireEvent.input(amount(), { target: { value: "4" } });
    await settleReads();

    expect(amount().value).toBe("4");
  });

  it("disables Save while the number is not a speed, saying why", async () => {
    const { user } = await open(EVERYTHING_SAVED);

    await type(user, "fast");

    expect(screen.getByText("Enter a speed such as 5 or 500k.")).toBeTruthy();
    expect(save().disabled).toBe(true);
  });

  it("does not save on the Enter that ends an input method's composition", async () => {
    const { user, calls } = await open(EVERYTHING_SAVED);
    await type(user, "4");

    fireEvent.keyDown(amount(), { key: "Enter", isComposing: true });
    fireEvent.keyDown(amount(), { key: "Enter", keyCode: 229 });
    await settleReads();
    expect(updates(calls)).toEqual([]);

    await user.keyboard("{Enter}");
    await settleReads();
    expect(updates(calls)).toHaveLength(1);
  });

  it("puts a refusal from its path under the field in the window's words, until the number is edited", async () => {
    const rule = { name: "outOfRange", min: 1_000, max: 2_000_000 };
    const refuse: Intercept = (method) => (method === "job.update" ? new EngineError({ code: 1104, message: "the engine's own words", data: { kind: "invalid_input", field: "downloadLimit", path: "downloadLimit", rule } as never }) : undefined);
    const { user } = await open(EVERYTHING_SAVED, refuse);

    await type(user, "5");
    await user.click(save());
    await settleReads();

    expect(screen.getByText("Enter a speed from 1 KB/s to 2 MB/s.")).toBeTruthy();
    expect(amount().getAttribute("aria-invalid")).toBe("true");
    expect(save().disabled).toBe(true);
    expect(screen.queryByText(/the engine's own words/)).toBeNull();

    await type(user, "1");
    expect(screen.queryByText("Enter a speed from 1 KB/s to 2 MB/s.")).toBeNull();
    expect(save().disabled).toBe(false);
  });
});
