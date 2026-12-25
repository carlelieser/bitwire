import { fireEvent, render, screen } from "@solidjs/testing-library";
import { beforeEach, describe, expect, it, vi } from "vitest";

import { toasts } from "../components/toasts";
import { plain } from "../i18n";
import type { PluginGateway } from "../plugins/gateway";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import type { Shell } from "../shell";
import { GatedPlugins } from "../testing/gatedPlugins";
import { settleReads } from "../testing/user";
import { AddWindow } from "./AddWindow";

const KNOWN = "https://files.example/known.iso";
const NEW = "https://files.example/new.iso";

/** The standalone add window over the fake engine, with the text the shell holds for it and a start's refused files' names. */
async function open(text: string, refused: string[] = []) {
  return (await openWith(text, { refused })).calls;
}

async function openWith(text: string, options: { refused?: string[]; plugins?: PluginGateway } = {}) {
  const refused = options.refused ?? [];
  const engine = new FakeEngine(SCENARIOS["request-options"], 1_800_000_000);
  await engine.jobAdd({ inputs: [KNOWN] });
  const transport = new FakeTransport(engine, SCENARIOS["request-options"].connection);
  const calls: string[] = [];
  const call = transport.call.bind(transport);
  transport.call = (method, params) => (calls.push(method), call(method, params));
  const shell = {
    onAddDownload: () => () => undefined,
    takeAddText: async () => ({ text, isFromStart: false }),
    onStartRefused: (listener: (names: string[]) => void) => (refused.length > 0 && listener(refused), () => undefined),
    onStartEmpty: () => () => undefined,
    onStartElsewhere: () => () => undefined,
    onStartNotUnicode: () => () => undefined,
    closeAddWindow: vi.fn(async () => undefined),
    notifyAdded: vi.fn(),
    chooseFolder: async () => null,
  } as unknown as Shell;
  render(() => <AddWindow transport={transport} shell={shell} plugins={options.plugins} />);
  await settleReads();
  return { calls, transport };
}

const links = () => screen.getByRole("textbox", { name: "Links" }) as HTMLTextAreaElement;

beforeEach(() => toasts.items.forEach((toast) => toasts.dismiss(toast.id)));

describe("the standalone add window", () => {
  it("finds duplicates through the engine and reads no list of jobs", async () => {
    const calls = await open(`${KNOWN}\n${NEW}`);

    expect(screen.getByText(/^Already in downloads \(/)).toBeTruthy();
    expect(calls).toContain("job.checkDuplicates");
    expect(calls).not.toContain("job.list");
  });

  it("tells a start's files that aren't on this computer where the person is looking", async () => {
    await open(KNOWN, ["links.txt"]);

    expect(toasts.items.map((toast) => plain(toast.message))).toEqual(["links.txt isn't on one of this computer's own drives, so Bitwire didn't open it. Copy it to one, then open it."]);
    expect(screen.getByText(/isn't on one of this computer's own drives/)).toBeTruthy();
  });
});

describe("the standalone add window across a reconnect", () => {
  it("keeps what was typed, and asks the engine about its rows again", async () => {
    const { calls, transport } = await openWith(NEW);
    fireEvent.input(links(), { target: { value: `${NEW}\n${KNOWN}` } });
    await vi.advanceTimersByTimeAsync(300);
    await settleReads();
    const asked = calls.filter((method) => method === "job.checkDuplicates").length;

    await transport.restart();
    await settleReads();

    expect(links().value).toBe(`${NEW}\n${KNOWN}`);
    expect(calls.filter((method) => method === "job.checkDuplicates")).toHaveLength(asked + 1);
    expect(screen.getByText(/^Already in downloads \(/)).toBeTruthy();
  });

  it("reads its plugins again, and follows them no more often than before", async () => {
    const plugins = new GatedPlugins();
    const { transport } = await openWith(NEW, { plugins: plugins.gateway });
    plugins.take("list").answer({ plugins: [], canSideload: false });
    await settleReads();
    const listening = plugins.listening;

    await transport.restart();
    await settleReads();

    expect(plugins.waiting("list")).toHaveLength(1);
    expect(plugins.listening).toBe(listening);
  });
});
