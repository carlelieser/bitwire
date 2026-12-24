// A magnet line or a local `.torrent` file while this build has no torrents
// (FEATURES F-2.10, P-38): its row says so, can't be checked, and the other
// rows still add; a row the engine names in its refusal is marked the same.

import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineError } from "../engine/errors";
import { fakeApi, type Intercept } from "../request/fakeApi";
import { settleReads } from "../testing/user";
import { EntryList } from "./EntryList";
import { type AddForm, createAddForm } from "./form";
import { NOT_AVAILABLE, TORRENTS_UNAVAILABLE } from "./torrentGate";

const MAGNET = "magnet:?xt=urn:btih:0123456789abcdef0123456789abcdef01234567";
const LINK = "https://files.example/f1-small.zip";
const SERVED_TORRENT = "https://files.example/f2-small.zip";

async function open(lines: string[], intercept?: Intercept) {
  const { api, calls } = await fakeApi("all", intercept);
  let form: AddForm | undefined;
  render(() => {
    form = createAddForm(api, lines.join("\n"), { findJob: () => undefined });
    return <EntryList form={form} sizeBase={1000} />;
  });
  await settleReads();
  return { form: form as AddForm, calls };
}

describe("torrent rows", () => {
  it("say they are not available, can't be checked, and are never probed", async () => {
    const { form, calls } = await open([MAGNET, LINK]);

    const [torrent, link] = screen.getAllByRole("listitem");
    expect(within(torrent as HTMLElement).getByRole("status").textContent).toBe(`${NOT_AVAILABLE}${TORRENTS_UNAVAILABLE}`);
    expect((within(torrent as HTMLElement).getByRole("checkbox") as HTMLInputElement).disabled).toBe(true);
    expect((within(link as HTMLElement).getByRole("checkbox") as HTMLInputElement).checked).toBe(true);
    form.toggle(MAGNET);
    expect(form.row(MAGNET)?.isChecked).toBe(false);
    expect(calls.filter(([, params]) => JSON.stringify(params).includes("magnet:"))).toEqual([]);
    expect(form.canSubmit()).toBe(true);
  });

  it("alone leave Download disabled", async () => {
    const { form } = await open([MAGNET]);

    expect(form.canSubmit()).toBe(false);
  });

  it("named in the engine's refusal are marked the same, and the rest can be sent again", async () => {
    const intercept: Intercept = (method, params) => {
      const inputs = (params as { inputs: unknown[] }).inputs;
      if (method !== "job.add" || inputs.length < 2) {
        return undefined;
      }
      return new EngineError({ code: 1104, message: "torrents are not available in this build", data: { kind: "invalid_input", detail: "torrents_unavailable", inputs: [1] } });
    };
    const { form } = await open([LINK, SERVED_TORRENT], intercept);

    await form.send(false, async () => undefined);
    await settleReads();

    expect(form.failure()).toBeNull();
    expect(form.row(SERVED_TORRENT)?.status).toEqual({ kind: "unavailable" });
    expect(form.row(SERVED_TORRENT)?.isChecked).toBe(false);
    expect(form.row(LINK)?.isChecked).toBe(true);
    expect(form.canSubmit()).toBe(true);
  });
});
