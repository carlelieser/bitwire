import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { QUEUE_WORK } from "../preview/queues";
import type { ScenarioName } from "../preview/scenario";
import { type Call, fakeApi } from "../request/fakeApi";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const FILM = "https://files.example/film.mkv";
const REPORT = "https://files.example/report.pdf";

interface Opening {
  scenario?: ScenarioName;
  queue?: string;
  /** The engine's method that is answered only once `release` is called. */
  holds?: string;
  /** The engine's method that fails. */
  fails?: string;
}

async function open(text: string, { scenario = "category-field", queue, holds, fails }: Opening = {}) {
  const { calls, transport } = await fakeApi(scenario);
  let release: () => void = () => undefined;
  const gate = new Promise<void>((resolve) => (release = resolve));
  const asked: Call[] = calls;
  const api = new EngineApi({
    call: async (method, params) => {
      asked.push([method, params]);
      if (method === fails) {
        throw new Error("the engine is not ready");
      }
      if (method === holds) {
        await gate;
      }
      return transport.call(method, params);
    },
  });
  render(() => (
    <LiveCategoriesWindow api={api} transport={transport}>
      <AddDialog api={api} transport={transport} isStandalone initial={text} queue={queue} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
    </LiveCategoriesWindow>
  ));
  await settleReads();
  return { calls, release: async () => (release(), await settleReads()) };
}

const trigger = () => screen.getByRole("button", { name: /^Category/ });
const folder = () => screen.getByLabelText("Folder") as HTMLInputElement;
const spaceAsked = (calls: Call[]) => calls.filter(([method]) => method === "fs.freeSpace").map(([, params]) => params as { directory?: string; queue?: string });

describe("the folder the add dialog says rows go to", () => {
  it("is the queue's own folder when the queue has one, not the category's", async () => {
    const { calls } = await open(FILM, { queue: QUEUE_WORK });
    await vi.advanceTimersByTimeAsync(400);

    expect(folder().placeholder).toBe("/Users/preview/Work");
    expect(screen.getByText("From queue Work")).toBeTruthy();
    expect(screen.queryByText(/^From the/)).toBeNull();
    expect(spaceAsked(calls).at(-1)).toEqual({ queue: QUEUE_WORK });
  });

  it("asks the free space of the default folder when the rows go to several category folders", async () => {
    const { calls } = await open(`${FILM}\n${REPORT}`);
    await vi.advanceTimersByTimeAsync(400);

    expect(screen.getByText("From each file's category")).toBeTruthy();
    expect(spaceAsked(calls).at(-1)?.directory).toBeUndefined();
  });

  it("is the default folder while sorting by category is off, though the field still says the category", async () => {
    const { calls } = await open(FILM, { scenario: "all" });
    await vi.advanceTimersByTimeAsync(400);

    expect(trigger().textContent).toContain("Automatic (Video)");
    expect(folder().placeholder).toBe("/Users/preview/Stored");
    expect(screen.getByText("Default folder")).toBeTruthy();
    expect(spaceAsked(calls).at(-1)?.directory).toBeUndefined();
  });

  it("claims no category while the probe that names a row is running, then follows its name", async () => {
    const { release } = await open(FILM, { holds: "job.probe" });

    expect(trigger().textContent).toBe("Automatic");
    expect(screen.queryByText(/^From the/)).toBeNull();
    expect(folder().placeholder).toBe("/Users/preview/Downloads");

    await release();

    expect(trigger().textContent).toContain("Automatic (Anime)");
    expect(folder().placeholder).toBe("/Volumes/Media/Anime");
  });

  it("claims no category folder when the queues could not be read, as one may have a folder of its own", async () => {
    await open(FILM, { fails: "queue.list" });

    expect(screen.getByText(/couldn't load your queues/)).toBeTruthy();
    expect(screen.queryByText(/^From the/)).toBeNull();
    expect(folder().placeholder).toBe("/Users/preview/Downloads");
  });
});

describe("the Category field when the settings cannot be read", () => {
  it("is disabled and says why, in the engine's words, and the folder claims no category", async () => {
    const { calls } = await open(FILM, { fails: "settings.get" });

    expect(screen.getByText("Bitwire couldn't read the categories: the engine is not ready")).toBeTruthy();
    expect(trigger().hasAttribute("disabled")).toBe(true);
    expect(trigger().textContent).toBe("Automatic");
    expect(screen.queryByText(/^From the/)).toBeNull();
    expect(calls.some(([method]) => method === "settings.get")).toBe(true);
  });
});
