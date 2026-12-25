// What the job list keeps across a reconnect to the engine, and what it reads
// again (P-147, FEATURES F-5.1 "Engine connection"): the window is never built
// again, and the new connection's full list is reconciled by job id.

import { fireEvent, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import type { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow, redrawn } from "../testing/mainWindow";
import { person, settleReads } from "../testing/user";

const grid = () => screen.getByRole("grid", { name: "Downloads" });
const rows = () => within(grid()).getAllByRole("row").slice(1);
const names = () => rows().map((row) => row.querySelector(".file-name")?.textContent ?? "");
const selectedNames = () => rows().filter((row) => row.getAttribute("aria-selected") === "true").map((row) => row.querySelector(".file-name")?.textContent);
const rowNamed = (name: string) => rows().find((row) => row.querySelector(".file-name")?.textContent === name);
const header = (label: string) => screen.getByRole("columnheader", { name: label });
const viewport = () => grid().querySelector(".job-viewport") as HTMLElement;
const pane = () => document.querySelector<HTMLElement>(".detail-pane");

/** Every job the engine has now, as `job.list` gives it. */
async function jobsOf(engine: FakeEngine): Promise<JobView[]> {
  return (await engine.jobList({ limit: 1000 })).jobs;
}

/** From the next read of the list on, the engine reports `id` finished: a live value that changed while the connection was down. */
function finishedOnNextRead(engine: FakeEngine, id: string) {
  const read = engine.jobList.bind(engine);
  engine.jobList = async (params) => {
    const page = await read(params);
    return { ...page, jobs: page.jobs.map((job) => (job.id === id ? { ...job, completedBytes: job.totalBytes ?? job.completedBytes } : job)) };
  };
}

async function reconnected(reconnect: () => Promise<void>) {
  await reconnect();
  await settleReads();
  await redrawn();
}

describe("the job list across a reconnect", () => {
  it("keeps its sort, filter, search, scroll and selection, and a sort by a live value orders again once the list loads", async () => {
    const { engine, reconnect } = await mountMainWindow(SCENARIOS.all);
    const user = person();
    await user.click(screen.getByRole("button", { name: /^Filter/ }));
    await user.click(screen.getByRole("checkbox", { name: "Downloading" }));
    await user.keyboard("{Escape}");
    await user.click(within(header("Progress")).getByRole("button"));
    await redrawn();
    const order = names();
    expect(order.length).toBeGreaterThan(1);
    await user.click(rowNamed(order[1] as string) as HTMLElement);
    viewport().scrollTop = 40;
    const first = (await jobsOf(engine)).find((job) => job.name === order[0]);
    finishedOnNextRead(engine, first?.id ?? "");

    await reconnected(reconnect);

    expect(screen.getByRole("button", { name: /^Filter/ }).textContent).toBe("Filter · 1");
    expect(header("Progress").getAttribute("aria-sort")).toBe("ascending");
    expect(viewport().scrollTop).toBe(40);
    expect(selectedNames()).toEqual([order[1]]);
    expect(names().indexOf(order[0] as string)).toBeGreaterThan(names().indexOf(order[1] as string));
  });

  it("keeps each row that still exists as it was drawn, shows a download added meanwhile, and lets a removed one go, out of the selection too", async () => {
    const { engine, reconnect } = await mountMainWindow(SCENARIOS.all);
    const user = person();
    const [kept, gone] = names();
    await user.click(rowNamed(kept as string) as HTMLElement);
    await user.keyboard("{Control>}");
    await user.click(rowNamed(gone as string) as HTMLElement);
    await user.keyboard("{/Control}");
    expect(selectedNames()).toEqual([kept, gone]);
    const keptRow = rowNamed(kept as string);
    const goneId = (await jobsOf(engine)).find((job) => job.name === gone)?.id ?? "";
    await engine.jobRemove({ ids: [goneId] });
    await engine.jobAdd({ inputs: ["https://files.example/added-while-away.iso"] });

    await reconnected(reconnect);

    expect(rowNamed(kept as string)).toBe(keptRow);
    expect(rowNamed(gone as string)).toBeUndefined();
    expect(selectedNames()).toEqual([kept]);
    viewport().scrollTop = Number.parseFloat((grid().querySelector(".job-rows") as HTMLElement).style.height);
    fireEvent.scroll(viewport());
    await redrawn();
    expect(names()).toContain("added-while-away.iso");
  });
});

describe("an open detail pane across a reconnect", () => {
  it("stays, on its tab, while its download still exists", async () => {
    const { reconnect } = await mountMainWindow(SCENARIOS.all);
    const user = person();
    const [name] = names();
    await user.click(rowNamed(name as string) as HTMLElement);
    await user.click(screen.getByRole("tab", { name: "Log" }));
    const shown = pane();

    await reconnected(reconnect);

    expect(pane()).toBe(shown);
    expect(screen.getByRole("tab", { name: "Log" }).getAttribute("aria-selected")).toBe("true");
  });

  it("shows nothing selected once its download is gone", async () => {
    const { engine, reconnect } = await mountMainWindow(SCENARIOS.all);
    const [name] = names();
    await person().click(rowNamed(name as string) as HTMLElement);
    expect(pane()).not.toBeNull();
    await engine.jobRemove({ ids: [(await jobsOf(engine)).find((job) => job.name === name)?.id ?? ""] });

    await reconnected(reconnect);

    expect(pane()).toBeNull();
    expect(selectedNames()).toEqual([]);
  });
});
