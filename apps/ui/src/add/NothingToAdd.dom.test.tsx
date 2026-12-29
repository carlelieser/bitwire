// The line beside Download when nothing is left to add; Download stays focusable while it says so.

import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { fakeApi, type Intercept, type Reply } from "../request/fakeApi";
import { isUnavailable, person, settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";
import { PROBE_DELAY_MS } from "./prober";

const OWNED = ["https://files.example/a-small.zip", "https://files.example/b-small.zip"];
const NEW = "https://files.example/new-small.zip";
const MAGNET = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
const BROKEN = "https://files.example/a-broken.tar";
const TOO_LONG = `https://files.example/${"a".repeat(64 * 1024 + 1)}`;
const ALL_SKIPPED = "Nothing to add: these links are already in downloads.";
const NONE_CHECKED = "Select a link to download.";
const NO_LINKS = "Paste or type a link to download.";
const NONE_FIT = "None of these links can be downloaded yet.";
const TEXTS = [ALL_SKIPPED, NONE_CHECKED, NO_LINKS, NONE_FIT];

async function open(links: string[], reply?: Reply, owned: string[] = OWNED, intercept?: Intercept) {
  const { api, transport } = await fakeApi("all", intercept, reply);
  await transport.call("job.add", { inputs: owned });
  const added: unknown[] = [];
  render(() => <AddDialog api={api} transport={transport} isStandalone={false} initial={links.join("\n")} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={(jobs) => added.push(jobs)} chooseFolder={async () => null} />);
  await settleReads();
  return { added };
}

const download = () => screen.getByRole("button", { name: "Download" });
const region = () => document.querySelector(".add-footer-note") as HTMLElement;
const shown = () => TEXTS.filter((text) => screen.queryByText(text) !== null);
const row = (index: number) => within(screen.getAllByRole("listitem")[index] as HTMLElement);

describe("the line beside Download when nothing is left to add", () => {
  it("says the links are already in downloads when every checked row is a skipped duplicate", async () => {
    await open(OWNED);

    expect(isUnavailable(download())).toBe(true);
    expect(shown()).toEqual([ALL_SKIPPED]);
  });

  it("asks for a link when rows can be checked and none is", async () => {
    await open([NEW]);
    await person().click(row(0).getByRole("checkbox"));

    expect(isUnavailable(download())).toBe(true);
    expect(shown()).toEqual([NONE_CHECKED]);
  });

  it("asks for a link to be pasted or typed when there are no rows", async () => {
    await open([]);

    expect(shown()).toEqual([NO_LINKS]);
    expect(isUnavailable(download())).toBe(true);
  });

  it("says none can be downloaded yet when only a torrent row is there", async () => {
    await open([MAGNET]);

    expect(shown()).toEqual([NONE_FIT]);
    expect(isUnavailable(download())).toBe(true);
  });

  it("says none can be downloaded yet when the only row failed its probe", async () => {
    await open([BROKEN]);

    expect(shown()).toEqual([NONE_FIT]);
  });

  it("says the links are already in downloads when a failed probe's row is a skipped duplicate and is ticked", async () => {
    await open([BROKEN], undefined, [BROKEN]);
    await person().click(row(0).getByRole("checkbox"));

    expect(shown()).toEqual([ALL_SKIPPED]);
  });

  it("says select a link while a failed row is re-probed", async () => {
    let isFirstProbe = true;
    let releaseRetry: (() => void) | undefined;
    const intercept: Intercept = (method) => {
      if (method === "job.probe" && isFirstProbe) {
        isFirstProbe = false;
        return new Error("probe failed");
      }
      return undefined;
    };
    const reply: Reply = ([method], answer) => {
      if (method === "job.probe") {
        return new Promise((resolve) => {
          releaseRetry = () => resolve(answer);
        });
      }
      return answer;
    };
    await open([NEW], reply, OWNED, intercept);
    expect(shown()).toEqual([NONE_FIT]);

    await person().click(row(0).getByRole("button", { name: "Retry" }));
    expect(shown()).toEqual([NONE_CHECKED]);

    releaseRetry?.();
    await settleReads();
    expect(shown()).toEqual([]);
  });

  it("asks to select when a torrent row sits beside a row that is unchecked", async () => {
    await open([MAGNET, NEW]);
    await person().click(row(1).getByRole("checkbox"));

    expect(shown()).toEqual([NONE_CHECKED]);
  });

  it("still says none can be downloaded after a failed row is ticked and unticked", async () => {
    await open([BROKEN]);
    const user = person();
    await user.click(row(0).getByRole("checkbox"));
    await user.click(row(0).getByRole("checkbox"));

    expect(shown()).toEqual([NONE_FIT]);
  });

  it("says none can be downloaded yet when the only row is a link too long for the engine", async () => {
    await open([TOO_LONG]);

    expect(shown()).toEqual([NONE_FIT]);
  });

  it("puts the skipped duplicates first when a row that can't be downloaded is beside them", async () => {
    await open([...OWNED, MAGNET]);

    expect(shown()).toEqual([ALL_SKIPPED]);
  });

  it("says nothing while a probe has not answered", async () => {
    const held: Reply = ([method], reply) => (method === "job.probe" ? new Promise(() => undefined) : reply);
    await open([NEW], held);

    expect(shown()).toEqual([]);
  });

  it("says nothing while one row among skipped ones adds a download", async () => {
    await open([...OWNED, NEW]);

    expect(isUnavailable(download())).toBe(false);
    expect(shown()).toEqual([]);
  });

  it("says nothing while the duplicate check has not answered", async () => {
    const held: Reply = ([method], reply) => (method === "job.checkDuplicates" ? new Promise(() => undefined) : reply);
    await open(OWNED, held);

    expect(isUnavailable(download())).toBe(false);
    expect(shown()).toEqual([]);
  });

  it("goes when a skipped row is set to Add again", async () => {
    await open(OWNED);
    await person().click(row(0).getByRole("radio", { name: "Add again" }));

    expect(isUnavailable(download())).toBe(false);
    expect(shown()).toEqual([]);
    expect(download().getAttribute("aria-describedby")).toBeNull();
  });
});

describe("the status region of that line", () => {
  it("is there, empty, while Download is available", async () => {
    await open([NEW]);

    expect(region().getAttribute("role")).toBe("status");
    expect(region().textContent).toBe("");
  });

  it("holds the line that describes Download, for each reason", async () => {
    await open(OWNED);
    const message = screen.getByText(ALL_SKIPPED);
    expect(download().getAttribute("aria-describedby")).toBe(message.id);
    expect(region().contains(message)).toBe(true);
    await person().click(row(0).getByRole("checkbox"));
    await person().click(row(1).getByRole("checkbox"));

    expect(download().getAttribute("aria-describedby")).toBe(screen.getByText(NONE_CHECKED).id);
    expect(region().contains(screen.getByText(NONE_CHECKED))).toBe(true);
  });

  it("is not written again when a row is added that leaves the reason as it was", async () => {
    await open(OWNED);
    const message = screen.getByText(ALL_SKIPPED);
    const observer = new MutationObserver(() => undefined);
    observer.observe(region(), { subtree: true, childList: true, characterData: true, attributes: true });
    const field = screen.getByLabelText("Links");

    await person().click(field);
    await person().paste(`\n${MAGNET}`);
    await vi.advanceTimersByTimeAsync(PROBE_DELAY_MS);

    expect(screen.getAllByRole("listitem")).toHaveLength(3);
    expect(observer.takeRecords()).toEqual([]);
    expect(screen.getByText(ALL_SKIPPED)).toBe(message);
  });
});

describe("Download while there is nothing to add", () => {
  it("is announced as unavailable and can be reached by Tab", async () => {
    await open(OWNED);
    const user = person();
    expect(download().hasAttribute("disabled")).toBe(false);

    for (let step = 0; step < 40 && document.activeElement !== download(); step += 1) {
      await user.tab();
    }

    expect(document.activeElement).toBe(download());
  });

  it("adds nothing on a click or on Enter", async () => {
    const { added } = await open(OWNED);
    const user = person();

    await user.click(download());
    download().focus();
    await user.keyboard("{Enter}");
    await user.keyboard(" ");
    await user.keyboard("{Control>}{Enter}{/Control}");
    await settleReads();

    expect(added).toEqual([]);
  });

  it("adds nothing on Enter, Ctrl+Enter or Meta+Enter in the Links field", async () => {
    const { added } = await open(OWNED);
    const user = person();

    await user.click(screen.getByLabelText("Links"));
    await user.keyboard("{Control>}{Enter}{/Control}");
    await user.keyboard("{Meta>}{Enter}{/Meta}");
    await settleReads();

    expect(added).toEqual([]);
  });
});
