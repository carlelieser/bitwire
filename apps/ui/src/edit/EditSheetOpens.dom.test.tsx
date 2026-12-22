import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { EVERYTHING_SAVED } from "../preview/requestJobs";
import { fakeApi } from "../request/fakeApi";
import { person, settle, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

const advanced = () => screen.getByRole("button", { name: /Advanced/ });

describe("the editor's Advanced section after the engine refuses an option", () => {
  it("opens when the refusal arrives and keeps the field being corrected", async () => {
    const user = person();
    const { api } = await fakeApi("request-options");
    const job = (await api.jobList()).jobs.find((entry) => entry.name === EVERYTHING_SAVED) as JobView;
    render(() => <EditSheet api={api} jobs={[job]} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
    await settleReads();
    await user.click(advanced());
    settle();
    await user.click(within(screen.getByRole("group", { name: "Headers" })).getByRole("button", { name: "Replace…" }));
    await user.type(screen.getByLabelText("Header 1 name"), "Host");
    await user.click(advanced());
    expect(advanced().getAttribute("aria-expanded")).toBe("false");

    await user.click(screen.getByRole("button", { name: "Save" }));
    await settleReads();
    expect(advanced().getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText(/Header 1's name can't be used/)).toBeTruthy();

    const field = screen.getByLabelText("Header 1 name");
    field.focus();
    await user.keyboard("{Backspace}");
    expect(screen.queryByText(/Header 1's name can't be used/)).toBeNull();
    expect(advanced().getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByLabelText("Header 1 name")).toBe(field);
    expect(document.activeElement).toBe(field);
  });
});
