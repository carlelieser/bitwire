import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { EngineApi, type JobView } from "../engine/rpc.gen";
import { CHOSEN_BY_HAND, FINISHED } from "../preview/categoryFieldJobs";
import { fakeApi } from "../request/fakeApi";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { person, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

async function open(name: string) {
  const { api, calls, transport } = await fakeApi("category-field");
  const job = (await api.jobList()).jobs.find((entry) => entry.name === name) as JobView;
  const [jobs, setJobs] = createSignal<readonly JobView[]>([job]);
  render(() => (
    <LiveCategoriesWindow api={api} transport={transport}>
      <EditSheet api={api} jobs={jobs()} queues={new Map()} sizeBase={1000} chooseFolder={async () => null} onClose={() => undefined} />
    </LiveCategoriesWindow>
  ));
  await settleReads();
  return { api, calls, job, setJobs, user: person() };
}

const trigger = () => screen.getByRole("button", { name: /^Category/ });
const updates = (calls: [string, unknown][]) => calls.filter(([method]) => method === "job.update").map(([, params]) => params);

async function choose(user: ReturnType<typeof person>, label: string) {
  trigger().focus();
  await user.keyboard("{Enter}");
  const options = screen.getAllByRole("option");
  const from = Math.max(0, options.findIndex((option) => option.getAttribute("aria-selected") === "true"));
  const steps = options.map((option) => option.textContent).indexOf(label) - from;
  await user.keyboard(`${steps < 0 ? "{ArrowUp}" : "{ArrowDown}"}`.repeat(Math.abs(steps)));
  await user.keyboard("{Enter}");
  await settleReads();
}

describe("the editor's Category field", () => {
  it("shows a category the rules chose as Automatic, and one chosen by hand as itself", async () => {
    await open("season-one.mkv");
    expect(trigger().textContent).toBe("Automatic (Anime)");
    expect(screen.getByText("Chosen from the name and type of the file.")).toBeTruthy();
  });

  it("follows the name typed for a job the rules sorted, as the engine sorts again when it is renamed, and goes back with the name", async () => {
    const { user } = await open("holiday-photos.zip");
    expect(trigger().textContent).toBe("Automatic (Archives)");

    await user.clear(screen.getByLabelText("Name"));
    await user.type(screen.getByLabelText("Name"), "holiday.mp4");
    expect(trigger().textContent).toBe("Automatic (Video)");

    await user.clear(screen.getByLabelText("Name"));
    await user.type(screen.getByLabelText("Name"), "holiday-photos.zip");
    expect(trigger().textContent).toBe("Automatic (Archives)");
  });

  it("shows a category chosen by hand, and sends null when it is handed back to the rules", async () => {
    const { calls, job, user } = await open(CHOSEN_BY_HAND);
    expect(trigger().textContent).toBe("Documents");
    expect(screen.getByText("Chosen by hand. Choose Automatic to go back to the rules.")).toBeTruthy();

    await choose(user, "Automatic (Anime)");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await settleReads();

    expect(updates(calls)).toEqual([{ id: job.id, category: null }]);
  });

  it("sends a category chosen by keyboard when Enter saves the sheet", async () => {
    const { calls, job, user } = await open("season-one.mkv");

    await choose(user, "Archives");
    screen.getByLabelText("Name").focus();
    await user.keyboard("{Enter}");
    await settleReads();

    expect(updates(calls)).toEqual([{ id: job.id, category: "archives" }]);
  });

  it("does not let a key an input method is composing with choose a category, nor Enter save", async () => {
    const { calls, user } = await open("season-one.mkv");

    fireEvent.keyDown(trigger(), { key: "d", keyCode: 229 });
    fireEvent.keyDown(screen.getByLabelText("Name"), { key: "Enter", isComposing: true });
    await settleReads();

    expect(trigger().textContent).toBe("Automatic (Anime)");
    expect(updates(calls)).toEqual([]);
    await user.click(screen.getByRole("button", { name: "Cancel" }));
  });

  it("shows the engine's refusal under the field, and keeps Save off until another is chosen", async () => {
    const { user } = await open("season-one.mkv");

    await choose(user, "Retired");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await settleReads();

    expect(screen.getByText("This category no longer exists. Choose another, or Automatic.")).toBeTruthy();
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(true);
    expect(screen.queryByText(/Couldn't/)).toBeNull();

    await choose(user, "Video");
    expect(screen.queryByText("This category no longer exists. Choose another, or Automatic.")).toBeNull();
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(false);
  });

  it("follows the job while it is open until a category is chosen in the sheet", async () => {
    const { job, setJobs, user } = await open("season-one.mkv");

    setJobs([{ ...job, category: "documents", isCategoryChosen: true }]);
    await settleReads();
    expect(trigger().textContent).toBe("Documents");

    await choose(user, "Archives");
    setJobs([{ ...job, category: "images", isCategoryChosen: true }]);
    await settleReads();
    expect(trigger().textContent).toBe("Archives");
  });
});

describe("the editor of a finished job", () => {
  it("saves on Enter once a category is chosen, though the field is the only control and a button", async () => {
    const { calls, job, user } = await open(FINISHED);

    await user.keyboard("{Enter}");
    expect(screen.queryByRole("listbox")).not.toBeNull();
    await user.keyboard("{Escape}");
    await choose(user, "Archives");
    expect(screen.queryByRole("listbox")).toBeNull();
    await user.keyboard("{Enter}");
    await settleReads();

    expect(updates(calls)).toEqual([{ id: job.id, category: "archives" }]);
  });

  it("offers its category alone, with no file fields or Advanced, and sends only the category", async () => {
    const { calls, job, user } = await open(FINISHED);

    expect(trigger().textContent).toBe("Automatic (Documents)");
    for (const label of ["Name", "Folder", "Queue", "Checksum"]) {
      expect(screen.queryByLabelText(label), label).toBeNull();
    }
    expect(screen.queryByRole("button", { name: /Advanced/ })).toBeNull();

    await choose(user, "Archives");
    await user.click(screen.getByRole("button", { name: "Save" }));
    await settleReads();

    expect(updates(calls)).toEqual([{ id: job.id, category: "archives" }]);
    expect(calls.some(([method]) => method === "job.get")).toBe(false);
  });
});

describe("the editor with the settings kept live", () => {
  it("shows a renamed built-in category by its new name, as the job's own and in Automatic", async () => {
    const { api, transport } = await fakeApi("category-field");
    const job = (await api.jobList()).jobs.find((entry) => entry.name === CHOSEN_BY_HAND) as JobView;
    render(() => (
      <LiveCategoriesWindow api={api} transport={transport}>
        <EditSheet api={api} jobs={[job]} queues={new Map()} sizeBase={1000} chooseFolder={async () => null} onClose={() => undefined} />
      </LiveCategoriesWindow>
    ));
    await settleReads();
    expect(trigger().textContent).toBe("Documents");

    const builtin = (await api.settingsGet())["categories.builtin"].map((entry) => (entry.id === "documents" ? { ...entry, name: "Papers" } : entry));
    await api.settingsPatch({ "categories.builtin": builtin });
    await settleReads();

    expect(trigger().textContent).toBe("Papers");
  });
});

describe("the editor when the settings cannot be read", () => {
  it("disables the field and says why, in the engine's words", async () => {
    const { api: real, transport } = await fakeApi("category-field");
    const job = (await real.jobList()).jobs.find((entry) => entry.name === "season-one.mkv") as JobView;
    const api = new EngineApi({ call: (method, params) => (method === "settings.get" ? Promise.reject(new Error("the engine is not ready")) : transport.call(method, params)) });
    render(() => (
      <LiveCategoriesWindow api={api} transport={transport}>
        <EditSheet api={api} jobs={[job]} queues={new Map()} sizeBase={1000} chooseFolder={async () => null} onClose={() => undefined} />
      </LiveCategoriesWindow>
    ));
    await settleReads();

    expect(screen.getByText("Bitwire couldn't read the categories: the engine is not ready")).toBeTruthy();
    expect(trigger().hasAttribute("disabled")).toBe(true);
  });
});
