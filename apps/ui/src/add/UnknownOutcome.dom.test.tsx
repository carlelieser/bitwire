// P-122 in the add dialog: an add whose connection closed before the engine
// answered may or may not have been made, so its alert is a warning with no
// Retry, which could add the downloads twice; a real refusal keeps today's.

import { cleanup, render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { EngineError, LinkError } from "../engine/errors";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

afterEach(cleanup);

const lost = () => new LinkError({ kind: "closed", cause: "reset", outcome: "unknown" }, { generation: 1, isStale: false });

async function add(initial: string, failure: Error) {
  const { api, transport } = await fakeApi("empty", (method) => (method === "job.add" ? failure : undefined));
  render(() => <AddDialog api={api} transport={transport} initial={initial} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />);
  await settleReads();
  await person().click(screen.getByRole("button", { name: "Download" }));
  await settleReads();
}

/** The dialog's alerts, by severity, with their text and buttons. */
const alerts = () =>
  [...document.querySelectorAll<HTMLElement>(".add-form > .bw-inline-alert")].map((alert) => ({
    severity: alert.dataset.severity,
    text: alert.querySelector(".bw-inline-alert-message")?.textContent,
    buttons: [...alert.querySelectorAll("button")].map((button) => button.textContent),
  }));

describe("an add whose outcome is unknown", () => {
  it("counts the downloads in a warning with no Retry", async () => {
    await add("https://files.example/a.bin\nhttps://files.example/b.bin", lost());

    expect(alerts()).toEqual([
      {
        severity: "warning",
        text: "Bitwire lost its connection to the engine before hearing back, so \u20682\u2069 downloads may or may not have been added. Check the list once it reconnects, before adding them again.",
        buttons: [],
      },
    ]);
  });

  it("names the one download", async () => {
    await add("https://files.example/a.bin", lost());

    const [alert] = alerts();
    expect(alert?.severity).toBe("warning");
    expect(alert?.text).toMatch(/^Bitwire lost its connection to the engine before hearing back, so \u2068[^\u2069]+\u2069 may or may not have been added\. Check the list once it reconnects, before adding them again\.$/);
    expect(alert?.buttons).toEqual([]);
  });

  it("keeps today's failure, with Retry, when the engine refused the add", async () => {
    await add("https://files.example/a.bin", new EngineError({ code: 1104, message: "The folder is full.", data: { kind: "invalid_input" } as never }));

    expect(alerts()).toEqual([{ severity: "danger", text: "The folder is full.", buttons: ["Retry"] }]);
  });
});
