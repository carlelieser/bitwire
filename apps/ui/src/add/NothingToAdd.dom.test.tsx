// The line beside Download when nothing is left to add (FEATURES §5 "Add dialog", "Messages").

import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { fakeApi } from "../request/fakeApi";
import { person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const OWNED = ["https://files.example/a-small.zip", "https://files.example/b-small.zip"];
const NEW = "https://files.example/new-small.zip";
const ALL_SKIPPED = "Nothing to add: these links are already in downloads.";
const NONE_CHECKED = "Select a link to download.";

async function open(links: string[]) {
  const { api, transport } = await fakeApi("all");
  await transport.call("job.add", { inputs: OWNED });
  render(() => <AddDialog api={api} transport={transport} isStandalone={false} initial={links.join("\n")} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />);
  await settleReads();
}

const download = () => screen.getByRole("button", { name: "Download" }) as HTMLButtonElement;
const line = (text: string) => screen.queryByText(text);
const row = (index: number) => within(screen.getAllByRole("listitem")[index] as HTMLElement);

describe("the line beside Download when nothing is left to add", () => {
  it("says the links are already in downloads when every checked row is a skipped duplicate", async () => {
    await open(OWNED);

    expect(download().disabled).toBe(true);
    expect(line(ALL_SKIPPED)).not.toBeNull();
    expect(line(NONE_CHECKED)).toBeNull();
  });

  it("asks for a link when no row is checked", async () => {
    await open([NEW]);
    await person().click(row(0).getByRole("checkbox"));

    expect(download().disabled).toBe(true);
    expect(line(NONE_CHECKED)).not.toBeNull();
    expect(line(ALL_SKIPPED)).toBeNull();
  });

  it("says nothing while one row among skipped ones adds a download", async () => {
    await open([...OWNED, NEW]);

    expect(download().disabled).toBe(false);
    expect(line(ALL_SKIPPED)).toBeNull();
    expect(line(NONE_CHECKED)).toBeNull();
  });

  it("is read as the reason Download is disabled, and announced politely", async () => {
    await open(OWNED);

    const message = line(ALL_SKIPPED) as HTMLElement;
    expect(download().getAttribute("aria-describedby")).toBe(message.id);
    expect(message.closest("[role=status]")).not.toBeNull();
  });

  it("goes when a skipped row is set to Add again", async () => {
    await open(OWNED);
    await person().click(row(0).getByRole("radio", { name: "Add again" }));

    expect(download().disabled).toBe(false);
    expect(line(ALL_SKIPPED)).toBeNull();
    expect(download().getAttribute("aria-describedby")).toBeNull();
  });
});
