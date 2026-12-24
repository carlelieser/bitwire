import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { fakeApi } from "../request/fakeApi";
import { settleReads } from "../testing/user";
import { EntryList } from "./EntryList";
import { createAddForm } from "./form";

const KNOWN = "https://files.example/known.iso";
const OTHER = "https://files.example/other.iso";
const HINT = "Its options won't be applied while it is skipped.";

async function open() {
  const { api } = await fakeApi("request-options");
  const existing = { id: "j1", state: "paused" } as JobView;
  let form: ReturnType<typeof createAddForm> | undefined;
  render(() => {
    form = createAddForm(api, `${KNOWN}\n${OTHER}`, { findJob: (input) => (input === KNOWN ? existing : undefined) });
    return <EntryList form={form} sizeBase={1000} />;
  });
  await settleReads();
  return form as NonNullable<typeof form>;
}

describe("the entry list", () => {
  it("says a skipped duplicate's options are not used, until it is added again", async () => {
    const form = await open();
    expect(screen.queryByText(HINT)).toBeNull();

    form.changeRequest(KNOWN, { userAgent: "Agent/1" });
    await settleReads();
    expect(screen.getByText(HINT)).toBeTruthy();

    form.choose(KNOWN, "add");
    await settleReads();
    expect(screen.queryByText(HINT)).toBeNull();
  });

  it("does not blame the checksum for a row whose options were refused", async () => {
    const form = await open();

    form.changeRequest(OTHER, { userAgent: "bad\u0001" });
    form.probe(OTHER);
    await settleReads();

    expect(form.entries().find((entry) => entry.input === OTHER)?.status.kind).toBe("refused");
    expect(screen.queryByText("Checksum not recognized")).toBeNull();
  });

  it("names an option that is not valid even when the probe found no size", async () => {
    const { api } = await fakeApi("request-options");
    const link = "https://files.example/unknown-size.iso";
    let form: ReturnType<typeof createAddForm> | undefined;
    render(() => {
      form = createAddForm(api, link, { findJob: () => undefined });
      return <EntryList form={form} sizeBase={1000} />;
    });
    await settleReads();
    expect(screen.getByText("Size unknown")).toBeTruthy();

    form?.changeRequest(link, { connections: "many" });
    await settleReads();

    expect(screen.getByText("Options not valid")).toBeTruthy();
    expect(screen.getByText("See Advanced")).toBeTruthy();
    expect(screen.queryByText("Size unknown")).toBeNull();
  });
});
