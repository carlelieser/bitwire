// The add dialog with many rows: what one change costs is counted, not
// timed, at two sizes of paste whose counts must be in proportion. Each row's plugin blocker is asked whenever the row is drawn or
// summed again, so how often it is asked, and for which rows, says how many
// rows a change made the dialog work on.

import { render } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { fakeApi } from "../request/fakeApi";
import { settleReads } from "../testing/user";
import { EntryList } from "./EntryList";
import { type AddForm, createAddForm } from "./form";
import { NO_PLUGINS } from "./pluginForms";

const SIZES = [100, 400];
const linksOf = (count: number) => Array.from({ length: count }, (_, index) => `https://files.example/f${index}-small.zip`);
const links = linksOf(SIZES[0] as number);

/** A dialog whose probes wait until the test lets them answer, whose adds the engine takes without making jobs, and that notes each row its rows and sums look at. */
async function open() {
  const { calls, transport } = await fakeApi("all");
  const held: (() => void)[] = [];
  const api = new EngineApi({
    call: (method, params) => {
      calls.push([method, params]);
      if (method === "job.add") {
        return Promise.resolve({ jobs: [] });
      }
      const answer = transport.call(method, params);
      return method === "job.probe" ? new Promise((resolve, reject) => held.push(() => answer.then(resolve, reject))) : answer;
    },
  });
  const looked: string[] = [];
  const plugins = {
    ...NO_PLUGINS,
    blocker: (entry: { input: string }) => {
      looked.push(entry.input);
      return undefined;
    },
  };
  let form: AddForm | undefined;
  render(() => {
    form = createAddForm(api, "", { findJob: () => undefined, pluginsFor: () => plugins });
    return <EntryList form={form} sizeBase={1000} />;
  });
  await settleReads();
  /** The rows looked at by `act`. */
  const lookedAt = async (act: () => unknown) => {
    looked.length = 0;
    await act();
    await settleReads();
    return [...looked];
  };
  /** Lets every probe answer, those sent as others answer too. */
  const answerAll = async () => {
    while (held.length > 0) {
      held.splice(0).forEach((answer) => answer());
      await settleReads();
    }
  };
  return { form: form as AddForm, held, calls, lookedAt, answerAll };
}

/** The rows a 240 px list of 37 px rows draws from its top: 7 in view and 8 beyond. */
const DRAWN = 7 + 8;

const others = (looked: readonly string[], input: string) => looked.filter((each) => each !== input);

describe("the add dialog with many rows", () => {
  it.each(SIZES)("looks at each of %i pasted rows once", async (count) => {
    const { form, lookedAt } = await open();

    const looked = await lookedAt(() => form.append(linksOf(count).join("\n")));

    expect(form.entries()).toHaveLength(count);
    expect(looked.length).toBe(count);
  });

  it("works on the answered row alone when one probe answers", async () => {
    const { form, held, lookedAt } = await open();
    form.append(links.join("\n"));
    await settleReads();

    const looked = await lookedAt(() => held[1]?.());

    expect(form.entries()[1]?.status.kind).toBe("ready");
    expect(looked.length).toBeGreaterThan(0);
    expect(others(looked, links[1] as string)).toEqual([]);
  });

  it.each(SIZES)("works on each of %i rows once as every probe answers, and the rows drawn once more", async (count) => {
    const { form, lookedAt, answerAll } = await open();
    form.append(linksOf(count).join("\n"));
    await settleReads();

    const looked = await lookedAt(answerAll);

    expect(form.entries().every((entry) => entry.status.kind === "ready")).toBe(true);
    expect(looked.length).toBe(count + DRAWN);
  });

  it("works on the changed row alone when one is unchecked or renamed", async () => {
    const { form, lookedAt, answerAll } = await open();
    form.append(links.join("\n"));
    await answerAll();

    expect(others(await lookedAt(() => form.toggle(links[7] as string)), links[7] as string)).toEqual([]);
    expect(others(await lookedAt(() => form.setName(links[9] as string, "renamed.zip")), links[9] as string)).toEqual([]);
    expect(form.canSubmit()).toBe(true);
  });

  it("adds every checked row in one call, probed or not", async () => {
    const { form, calls } = await open();
    form.append(links.join("\n"));
    await settleReads();
    form.toggle(links[0] as string);

    await form.send(false, async () => undefined);

    const adds = calls.filter(([method]) => method === "job.add");
    expect(adds).toHaveLength(1);
    expect((adds[0]?.[1] as { inputs: unknown[] }).inputs).toHaveLength(links.length - 1);
  });
});
