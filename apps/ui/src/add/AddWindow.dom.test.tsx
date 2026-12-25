import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { settleReads } from "../testing/user";
import { AddWindow } from "./AddWindow";

const KNOWN = "https://files.example/known.iso";
const NEW = "https://files.example/new.iso";

/** The standalone add window over the fake engine, with the text the shell holds for it. */
async function open(text: string) {
  const engine = new FakeEngine(SCENARIOS["request-options"], 1_800_000_000);
  await engine.jobAdd({ inputs: [KNOWN] });
  const transport = new FakeTransport(engine, SCENARIOS["request-options"].connection);
  const calls: string[] = [];
  const call = transport.call.bind(transport);
  transport.call = (method, params) => (calls.push(method), call(method, params));
  const shell = {
    onAddDownload: () => () => undefined,
    takeAddText: async () => ({ text, isFromStart: false }),
    closeAddWindow: vi.fn(async () => undefined),
    notifyAdded: vi.fn(),
    chooseFolder: async () => null,
  } as unknown as Shell;
  render(() => <AddWindow transport={transport} shell={shell} />);
  await settleReads();
  return calls;
}

describe("the standalone add window", () => {
  it("finds duplicates through the engine and reads no list of jobs", async () => {
    const calls = await open(`${KNOWN}\n${NEW}`);

    expect(screen.getByText(/^Already in downloads \(/)).toBeTruthy();
    expect(calls).toContain("job.checkDuplicates");
    expect(calls).not.toContain("job.list");
  });
});
