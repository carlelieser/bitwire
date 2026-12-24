import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { settleReads } from "../testing/user";
import { createAdvancedState } from "./advanced";
import { AdvancedSection } from "./AdvancedSection";
import { createAddForm } from "./form";

const FIRST = "https://files.example/a.iso";
const SECOND = "https://cdn.example/b.iso";

async function open() {
  const { api } = await fakeApi("request-options");
  const state = createAdvancedState(localStorage);
  let form: ReturnType<typeof createAddForm> | undefined;
  const shown = (input: string) => form?.entries().find((entry) => entry.input === input);
  render(() => {
    form = createAddForm(api, `${FIRST}\n${SECOND}`, { findJob: () => undefined });
    return <>{form.entries().map((entry) => (form?.selected()?.input === entry.input ? <AdvancedSection form={form as never} entry={entry} state={state} fallback={undefined} /> : null))}</>;
  });
  await settleReads();
  return { form: form as NonNullable<typeof form>, shown };
}

describe("a refusal from job.add lands from its path", () => {
  it("shows under the refused header row of the second link, counting the rows sent, and nowhere in the first", async () => {
    const { form } = await open();
    form.changeRequest(FIRST, { headers: { kind: "set", value: [{ name: "X-One", value: "1" }] } });
    form.changeRequest(SECOND, { headers: { kind: "set", value: [{ name: "X-Two", value: "2" }, { name: "", value: "" }, { name: "Host", value: "x" }] } });

    await form.send(false, async () => undefined);
    form.select(FIRST);
    await settleReads();
    expect(screen.queryByText(/can't be used/)).toBeNull();

    form.select(SECOND);
    await settleReads();
    const message = screen.getByText(/Header 3's name can't be used/);
    expect(message.closest(".request-header")).toBe(screen.getByLabelText("Header 3 name").closest(".request-header"));
    expect(screen.getByLabelText("Header 3 name").getAttribute("aria-invalid")).toBe("true");
    expect(screen.getByLabelText("Header 1 name").getAttribute("aria-invalid")).toBe("false");
    expect(screen.getByRole("button", { name: /Advanced/ }).getAttribute("aria-expanded")).toBe("true");
  });
});

describe("a refusal of a header's value", () => {
  it("marks the value cell of the second link's refused row and not its name or the other rows", async () => {
    const { form } = await open();
    form.changeRequest(FIRST, { headers: { kind: "set", value: [{ name: "X-One", value: "1" }] } });
    form.changeRequest(SECOND, { headers: { kind: "set", value: [{ name: "X-Two", value: "2" }, { name: "X-Three", value: "bad\u0001" }] } });

    await form.send(false, async () => undefined);
    form.select(FIRST);
    await settleReads();
    expect(screen.queryByText(/can't be used/)).toBeNull();

    form.select(SECOND);
    await settleReads();
    const message = screen.getByText("Header 2's value can't be used: it must be printable ASCII, at most 8 KiB.");
    expect(message.closest(".request-header")).toBe(screen.getByLabelText("Header 2 value").closest(".request-header"));
    expect(screen.getByLabelText("Header 2 value").getAttribute("aria-invalid")).toBe("true");
    expect(screen.getByLabelText("Header 2 name").getAttribute("aria-invalid")).toBe("false");
    expect(screen.getByLabelText("Header 1 value").getAttribute("aria-invalid")).toBe("false");
  });
});
