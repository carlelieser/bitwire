import { render, screen, within } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import type { JobView } from "../engine/rpc.gen";
import { Connections } from "./Connections";

const JOB = {
  targetConnections: 8,
  connections: [{ host: "cdn1.example.com", bytesPerSecond: 4_000_000, isRacer: false, remaining: [2_500_000_000, 3_400_000_000], retries: 2, status: "downloading" }],
} as unknown as JobView;

const columns = () => within(screen.getByRole("table")).getAllByRole("columnheader");
const row = () => within(screen.getByRole("table")).getAllByRole("row")[1] as HTMLElement;

describe("the Connections table in a narrow pane (P-172)", () => {
  it("marks Retries and the byte range as the columns that give way, Retries first, and never marks host, speed or status", () => {
    render(() => <Connections detail={JOB} sizeBase={1000} />);

    const given = Object.fromEntries(columns().map((header) => [header.textContent?.trim(), header.className]));

    expect(given["Retries"]).toContain("col-retries");
    expect(given["Still to fetch"]).toContain("col-range");
    expect(given["Host"]).not.toMatch(/col-(retries|range)/);
    expect(given["Speed"]).not.toMatch(/col-(retries|range)/);
    expect(given["Status"]).not.toMatch(/col-(retries|range)/);
    expect(row().querySelector("td.col-retries")).not.toBeNull();
    expect(row().querySelector("td.col-range")).not.toBeNull();
  });

  it("keeps every value, dropped or not, in the row's tooltip and accessible name", () => {
    render(() => <Connections detail={JOB} sizeBase={1000} />);

    const full = "cdn1.example.com, 2.5–3.4 GB, 4.0 MB/s, Downloading, 2 retries";

    expect(row().getAttribute("title")).toBe(full);
    expect(row().getAttribute("aria-label")).toBe(full);
  });

  it("cuts a host that does not fit in the middle, so its start and its end both show", () => {
    render(() => <Connections detail={JOB} sizeBase={1000} />);

    const host = row().querySelector("td")!;

    expect(host.querySelector(".host-head")?.textContent).toBe("cdn1.example");
    expect(host.querySelector(".host-tail")?.textContent).toBe(".com");
    expect(host.textContent).toBe("cdn1.example.com");
  });
});
