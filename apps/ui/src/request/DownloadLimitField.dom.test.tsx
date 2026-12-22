import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { RequestRefusals } from "./refusal";
import { person, settle } from "../testing/user";
import { DownloadLimitField } from "./DownloadLimitField";
import { blankDraft, type RequestDraft } from "./model";

function open(start: Partial<RequestDraft> = {}, refusals: RequestRefusals = {}) {
  const user = person();
  const [draft, setDraft] = createSignal<RequestDraft>({ ...blankDraft(), ...start });
  const edited: string[] = [];
  render(() => <DownloadLimitField draft={draft()} refusals={refusals} onChange={(change) => setDraft({ ...draft(), ...change })} onEdit={(field) => edited.push(field)} />);
  return { user, draft, edited };
}

const amount = () => screen.getByLabelText("Speed limit, amount") as HTMLInputElement;
const toggle = () => screen.getByRole("switch", { name: "Speed limit" });

describe("a job's speed limit field", () => {
  it("starts off with no limit of its own, and turning it on starts at 1 MB/s with the hint about the tightest limit", async () => {
    const { user, draft, edited } = open();
    expect(screen.getByText("No limit of its own")).toBeTruthy();
    expect(amount().disabled).toBe(true);

    await user.click(toggle());

    expect(draft().downloadLimit).toEqual({ isOn: true, amount: "1", unit: "MB" });
    expect(screen.getByText("The tightest of this, its queue's, and the engine's limit applies.")).toBeTruthy();
    expect(edited).toEqual(["downloadLimit"]);
  });

  it("takes a number from the keyboard and commits it on Enter", async () => {
    const { user, draft } = open({ downloadLimit: { isOn: true, amount: "1", unit: "MB" } });

    await user.clear(amount());
    await user.type(amount(), "500");
    await user.keyboard("{Enter}");

    expect(draft().downloadLimit.amount).toBe("500");
  });

  it("says why a number is not a speed under the field, marking it invalid", () => {
    open({ downloadLimit: { isOn: true, amount: "200000", unit: "MB" } });

    expect(screen.getByText("Enter a speed from 1 KB/s to 100 GB/s.")).toBeTruthy();
    expect(amount().getAttribute("aria-invalid")).toBe("true");
    expect(screen.queryByText("The tightest of this, its queue's, and the engine's limit applies.")).toBeNull();
  });

  it("shows the engine's refusal in place of the hint, and nothing is marked on a field with no refusal", () => {
    open({ downloadLimit: { isOn: true, amount: "3", unit: "MB" } }, { downloadLimit: { text: "Enter a speed from 1 KB/s to 2 MB/s." } });

    expect(screen.getByText("Enter a speed from 1 KB/s to 2 MB/s.")).toBeTruthy();
    expect(amount().getAttribute("aria-invalid")).toBe("true");
  });

  it("switching off clears the limit of its own", async () => {
    const { user, draft } = open({ downloadLimit: { isOn: true, amount: "3", unit: "MB" } });

    await user.click(toggle());
    settle();

    expect(draft().downloadLimit.isOn).toBe(false);
    expect(screen.getByText("No limit of its own")).toBeTruthy();
  });
});

describe("what the field says is read from the switch and as it changes", () => {
  it("gives the group the message's id, whether it is the hint or the problem", async () => {
    const { user } = open({ downloadLimit: { isOn: true, amount: "1", unit: "MB" } });
    const group = screen.getByRole("group", { name: "Speed limit" });
    const hint = screen.getByText("The tightest of this, its queue's, and the engine's limit applies.");
    expect(group.getAttribute("aria-describedby")).toBe(hint.id);
    expect(screen.queryByRole("alert")).toBeNull();

    await user.clear(amount());
    await user.type(amount(), "x");

    const problem = screen.getByRole("alert");
    expect(group.getAttribute("aria-describedby")).toBe(problem.id);
    expect(amount().getAttribute("aria-describedby")).toBe(problem.id);
  });

  it("keeps one alert through the keystrokes that leave the problem the same", async () => {
    const { user } = open({ downloadLimit: { isOn: true, amount: "x", unit: "MB" } });
    const alert = screen.getByRole("alert");

    await user.type(amount(), "yz");

    expect(screen.getByRole("alert")).toBe(alert);
    expect(alert.textContent).toBe("Enter a speed such as 5 or 500k.");
  });
});

describe("a number typed with its own unit", () => {
  it("is taken as that speed, and the field then shows the number and unit apart", async () => {
    const { user, draft } = open({ downloadLimit: { isOn: true, amount: "1", unit: "MB" } });

    await user.clear(amount());
    await user.type(amount(), "500k");
    expect(screen.queryByRole("alert")).toBeNull();
    await user.keyboard("{Enter}");

    expect(draft().downloadLimit).toEqual({ isOn: true, amount: "500", unit: "KB" });
  });

  it("gives way to a unit chosen afterwards, which keeps the number", async () => {
    const { user, draft } = open({ downloadLimit: { isOn: true, amount: "2m", unit: "MB" } });

    await user.click(screen.getByRole("button", { name: "Speed limit, unit MB/s" }));
    await user.click(screen.getByRole("option", { name: "KB/s" }));

    expect(draft().downloadLimit).toEqual({ isOn: true, amount: "2", unit: "KB" });
  });
});
