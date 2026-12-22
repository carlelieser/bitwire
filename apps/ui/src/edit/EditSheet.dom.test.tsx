import { fireEvent, render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { EVERYTHING_SAVED } from "../preview/requestJobs";
import { fakeApi } from "../request/fakeApi";
import { person, settle, settleReads } from "../testing/user";
import { EditSheet } from "./EditSheet";

async function open() {
  const user = person();
  const { api } = await fakeApi("request-options");
  const job = (await api.jobList()).jobs.find((entry) => entry.name === EVERYTHING_SAVED) as JobView;
  render(() => <EditSheet api={api} jobs={[job]} queues={new Map()} sizeBase={1000} chooseFolder={() => Promise.resolve(null)} onClose={() => undefined} />);
  await settleReads();
  await user.click(screen.getByRole("button", { name: /Advanced/ }));
  settle();
  return user;
}

const group = (label: string) => screen.getByRole("group", { name: label });
const press = (label: string, name: string) => within(group(label)).getByRole("button", { name });

describe("the editor's saved secrets", () => {
  it("reads names and counts, with the referrer as its site only", async () => {
    await open();

    expect(screen.getByText("2 headers saved: Authorization, X-Api-Key. Values are not shown.")).toBeTruthy();
    expect((screen.getByLabelText("Referrer") as HTMLInputElement).value).toBe("https://example.com");
    expect(screen.getByText("Only its site is shown; the page is kept unless you change it.")).toBeTruthy();
  });

  it("follows focus through Replace…, Keep saved, Remove, and Keep", async () => {
    const user = await open();
    press("Headers", "Replace…").focus();
    await user.keyboard("{Enter}");
    settle();
    expect(document.activeElement).toBe(screen.getByLabelText("Header 1 name"));

    press("Headers", "Keep saved").focus();
    await user.keyboard("{Enter}");
    settle();
    expect(document.activeElement).toBe(press("Headers", "Replace…"));

    press("Cookies", "Remove").focus();
    await user.keyboard("{Enter}");
    settle();
    expect(document.activeElement).toBe(press("Cookies", "Keep"));
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(false);

    await user.keyboard("{Enter}");
    settle();
    expect(document.activeElement).toBe(press("Cookies", "Replace…"));
  });

  it("puts a refused header under its row from the path, after Save", async () => {
    const user = await open();
    press("Headers", "Replace…").focus();
    await user.keyboard("{Enter}");
    settle();
    await user.type(screen.getByLabelText("Header 1 name"), "Host");
    await user.type(screen.getByLabelText("Header 1 value"), "x");

    await user.click(screen.getByRole("button", { name: "Save" }));
    await settleReads();

    expect(screen.getByText(/Header 1's name can't be used/).closest(".request-header")).toBe(screen.getByLabelText("Header 1 name").closest(".request-header"));
    expect(screen.getByLabelText("Header 1 value").getAttribute("aria-invalid")).toBe("false");
    expect(screen.getByRole("button", { name: "Save" }).hasAttribute("disabled")).toBe(true);
  });

  it("marks the value cell, and only it, when the engine refuses a header's value", async () => {
    const user = await open();
    press("Headers", "Replace…").focus();
    await user.keyboard("{Enter}");
    settle();
    await user.type(screen.getByLabelText("Header 1 name"), "X-Token");
    fireEvent.input(screen.getByLabelText("Header 1 value"), { target: { value: "bad\u0001" } });

    await user.click(screen.getByRole("button", { name: "Save" }));
    await settleReads();

    expect(screen.getByText("Header 1's value can't be used: it must be printable ASCII, at most 8 KiB.").closest(".request-header")).toBe(screen.getByLabelText("Header 1 value").closest(".request-header"));
    expect(screen.getByLabelText("Header 1 value").getAttribute("aria-invalid")).toBe("true");
    expect(screen.getByLabelText("Header 1 name").getAttribute("aria-invalid")).toBe("false");
  });
});
