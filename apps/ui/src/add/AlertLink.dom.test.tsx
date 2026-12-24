// The add dialog's error alert over a refusal that quotes a long link
// (DESIGN §4.3 "Inline alert"): the text breaks anywhere and scrolls past
// eight lines, so it never widens the dialog, and none of it is cut.

import { cleanup, render, screen } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import components from "../components/components.css?raw";
import { EngineError } from "../engine/errors";
import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const LINK = `https://files.example/${"segment/".repeat(256)}file.bin`;
const REASON = `storage.default_dir is not an existing folder: ${LINK}`;

let style: HTMLStyleElement | undefined;
afterEach(() => {
  cleanup();
  style?.remove();
});

async function refusedAdd() {
  style = document.createElement("style");
  style.textContent = components;
  document.head.append(style);
  const refusal = new EngineError({ code: 1104, message: REASON, data: { kind: "invalid_input" } as never });
  const { api, transport } = await fakeApi("empty", (method) => (method === "job.add" ? refusal : undefined));
  render(() => <AddDialog api={api} transport={transport} initial="https://files.example/a.bin" findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />);
  await settleReads();
  await person().click(screen.getByRole("button", { name: "Download" }));
  await settleReads();
}

describe("the add dialog's alert over a refusal quoting a 2 KB link", () => {
  it("holds all of it, breaking the link anywhere and scrolling past eight lines, with Retry beside it", async () => {
    await refusedAdd();

    const alert = screen.getByRole("alert");
    const message = alert.querySelector(".bw-inline-alert-message") as HTMLElement;
    const styles = getComputedStyle(message);
    expect(message.textContent).toBe(REASON);
    expect([styles.getPropertyValue("overflow-wrap"), styles.minWidth, styles.overflowY, styles.maxHeight]).toEqual(["anywhere", "0px", "auto", "160px"]);
    expect(alert.querySelector("button")?.textContent).toBe("Retry");
  });
});
