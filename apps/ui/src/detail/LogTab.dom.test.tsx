import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { Tabs } from "../components";
import { EngineApi, type JobView, type LogEntryView } from "../engine/rpc.gen";
import type { Row } from "../jobs/table";
import { job } from "../sidebar/fixtures";
import { person, settleReads } from "../testing/user";
import { LogTab } from "./LogTab";

const ADDED: LogEntryView = { seq: 1, at: 1_800_000_000, level: "info", kind: "added" };
const OFFLINE: LogEntryView = { seq: 2, at: 1_800_000_001, level: "warning", kind: "offline" };
const INTERRUPTED: LogEntryView = { seq: 3, at: 1_800_000_002, level: "error", kind: "interrupted" };
const STARTED: LogEntryView = { seq: 4, at: 1_800_000_003, level: "info", kind: "started" };

/** An engine whose log is `entries`, answering `job.get` as the real one does. */
function engine(entries: LogEntryView[]) {
  const reads: unknown[] = [];
  const api = new EngineApi({
    call: (_method, params) => {
      const { logAfter = 0 } = params as { logAfter?: number };
      reads.push(params);
      return Promise.resolve({ log: { entries: entries.filter((entry) => entry.seq > logAfter), hasEarlier: false } });
    },
  });
  return { api, reads, add: (entry: LogEntryView) => void entries.push(entry) };
}

const rowOf = (data: JobView): Row => ({ job: data, speed: 0, connections: 0, revision: 0 });
const running = () => job("j1", { state: "active" });

/** jsdom lays nothing out: give the list a height, and a scroll position that stays where it is put. */
function layOut(list: HTMLElement) {
  let top = 0;
  Object.defineProperties(list, {
    scrollHeight: { value: 1000 },
    clientHeight: { value: 100 },
    scrollTop: { get: () => top, set: (value: number) => void (top = value) },
  });
}

const entryTexts = () => screen
    .queryAllByRole("listitem")
    .map((item) => item.textContent ?? "")
    .filter((text) => /(Info|Warning|Error): /.test(text));
const announced = () => screen.getByRole("status").textContent;

function Pane(props: { api: EngineApi; row: () => Row }) {
  return <LogTab api={props.api} row={props.row()} sizeBase={1000} isConnected={true} />;
}

function tabbed(api: EngineApi) {
  const [tab, setTab] = createSignal<"overview" | "log">("overview");
  render(() => (
    <Tabs
      label="Details"
      value={tab()}
      onChange={setTab}
      tabs={[
        { value: "overview", label: "Overview", content: () => <p>Overview text</p> },
        { value: "log", label: "Log", content: () => <Pane api={api} row={() => rowOf(running())} /> },
      ]}
    />
  ));
}

describe("log tab", () => {
  it("reads only while it is the selected tab", async () => {
    const user = person();
    const fake = engine([ADDED]);
    tabbed(fake.api);
    await settleReads();
    expect(fake.reads).toEqual([]);
    expect(screen.queryByRole("region", { name: "Log entries" })).toBeNull();
    await user.click(screen.getByRole("tab", { name: "Log" }));
    await settleReads();
    expect(fake.reads.length).toBeGreaterThan(0);
    const seen = fake.reads.length;
    await user.click(screen.getByRole("tab", { name: "Overview" }));
    await vi.advanceTimersByTimeAsync(1_000);
    expect(fake.reads.length).toBe(seen);
    expect(screen.queryByRole("region", { name: "Log entries" })).toBeNull();
  });

  it("keeps the announcement and the scroll position when the job's data is replaced", async () => {
    const fake = engine([ADDED]);
    const [row, setRow] = createSignal(rowOf(running()));
    render(() => <Pane api={fake.api} row={row} />);
    await settleReads();
    const list = screen.getByRole("region", { name: "Log entries" });
    layOut(list);
    fake.add(OFFLINE);
    await vi.advanceTimersByTimeAsync(250);
    const heard = announced();
    expect(heard).toContain("Waiting for the network.");
    list.scrollTop = 300;
    fireEvent.scroll(list);
    setRow(rowOf({ ...running(), completedBytes: 10 }));
    expect(announced()).toBe(heard);
    expect(list.scrollTop).toBe(300);
  });

  it("jumps to the latest entry from the keyboard, focusing the list", async () => {
    const user = person();
    const fake = engine([ADDED, OFFLINE]);
    render(() => <Pane api={fake.api} row={() => rowOf(running())} />);
    await settleReads();
    const list = screen.getByRole("region", { name: "Log entries" });
    layOut(list);
    list.scrollTop = 0;
    fireEvent.scroll(list);
    list.focus();
    await user.tab();
    expect(document.activeElement).toBe(screen.getByRole("button", { name: "Jump to latest" }));
    await user.keyboard("{Enter}");
    expect(list.scrollTop).toBe(1000);
    expect(document.activeElement).toBe(list);
    expect(screen.queryByRole("button", { name: "Jump to latest" })).toBeNull();
  });

  it("lists by level from the keyboard and announces nothing for it", async () => {
    const user = person();
    const fake = engine([ADDED, OFFLINE, INTERRUPTED]);
    render(() => <Pane api={fake.api} row={() => rowOf(running())} />);
    await settleReads();
    fake.add(STARTED);
    await vi.advanceTimersByTimeAsync(250);
    const heard = announced();
    expect(heard).toContain("Started");
    expect(entryTexts()).toHaveLength(4);
    await user.tab();
    await user.tab();
    await user.keyboard(" ");
    expect(screen.getByRole("button", { name: "Warning" }).getAttribute("aria-pressed")).toBe("false");
    expect(entryTexts().some((text) => text.includes("Waiting for the network."))).toBe(false);
    expect(entryTexts()).toHaveLength(3);
    await user.tab({ shift: true });
    await user.keyboard("{Enter}");
    expect(entryTexts()).toHaveLength(1);
    expect(announced()).toBe(heard);
  });
});
