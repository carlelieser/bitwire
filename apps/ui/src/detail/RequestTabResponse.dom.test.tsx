import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { RequestView } from "../engine/rpc.gen";
import { engine, Pane, paused, rowOf } from "../testing/requestPane";
import { person, settleReads } from "../testing/user";

const ANSWERED: RequestView = {
  method: "GET",
  lastResponse: {
    status: 206,
    headers: [{ name: "content-type", value: "text/plain" }, { name: "set-cookie" }, { name: "www-authenticate" }],
    omittedHeaders: 2,
    answeredBy: "https://cdn.example.net",
  },
};

describe("request tab, method and last response", () => {
  it("shows the method the engine reports", async () => {
    render(() => <Pane api={engine({ j1: ANSWERED }).api} row={() => rowOf(paused())} />);
    await settleReads();

    expect(screen.getByText("Method").nextElementSibling?.textContent).toBe("GET");
  });

  it("keeps the last response closed until asked, then lists the status and headers", async () => {
    const user = person();
    render(() => <Pane api={engine({ j1: ANSWERED }).api} row={() => rowOf(paused())} />);
    await settleReads();
    const trigger = screen.getByRole("button", { name: "Last response" });
    expect(trigger.getAttribute("aria-expanded")).toBe("false");
    expect(screen.queryByText("206")).toBeNull();

    await user.click(trigger);

    expect(trigger.getAttribute("aria-expanded")).toBe("true");
    expect(screen.getByText("206")).toBeTruthy();
    expect(screen.getByText("text/plain")).toBeTruthy();
    expect(screen.getByText("2 headers hold values that are not shown: set-cookie, www-authenticate.")).toBeTruthy();
    expect(screen.queryAllByText("Value not shown.")).toHaveLength(0);
    expect(screen.getByText("Answered by").nextElementSibling?.textContent).toBe("https://cdn.example.net");
    expect(screen.getByText("2 more headers are not listed.")).toBeTruthy();
  });

  it("names no site when the engine names none, and gives a long header name its own wrapping cell", async () => {
    const user = person();
    const name = "x-".repeat(64);
    const view: RequestView = { method: "GET", lastResponse: { status: 200, headers: [{ name, value: "1" }] } };
    render(() => <Pane api={engine({ j1: view }).api} row={() => rowOf(paused())} />);
    await settleReads();
    await user.click(screen.getByRole("button", { name: "Last response" }));

    expect(screen.queryByText("Answered by")).toBeNull();
    const cell = screen.getByText(name);
    expect(cell.closest("dl")?.classList.contains("request-response")).toBe(true);
  });

  it("has no method row and no disclosure for a job the engine has not probed", async () => {
    render(() => <Pane api={engine({ j1: {} }).api} row={() => rowOf(paused())} />);
    await settleReads();

    expect(screen.queryByText("Method")).toBeNull();
    expect(screen.queryByRole("button", { name: "Last response" })).toBeNull();
  });
});
