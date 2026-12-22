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
