import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import type { ScenarioName } from "../preview/scenario";
import { type Call, fakeApi } from "../request/fakeApi";
import { LiveCategoriesWindow } from "../testing/liveCategories";
import { settleReads } from "../testing/user";
import { AddDialog } from "./AddDialog";

const FILM = "https://files.example/film.mkv";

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
      <AddDialog api={api} isStandalone initial={text} queue={queue} findJob={() => undefined} sizeBase={1000} isMac={false} onClose={() => undefined} onAdded={() => undefined} chooseFolder={async () => null} />
    </LiveCategoriesWindow>
  ));
  await settleReads();
  return { calls, release: async () => (release(), await settleReads()) };
}

const trigger = () => screen.getByRole("button", { name: /^Category/ });
const folder = () => screen.getByLabelText("Folder") as HTMLInputElement;

describe("the folder the add dialog says rows go to", () => {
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
