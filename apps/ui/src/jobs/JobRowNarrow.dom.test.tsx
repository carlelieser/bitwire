// What gives way in a row as the list narrows, once the columns that can go
// have gone (P-167, P-173): Progress shows its bar alone, State keeps its
// icon and word whole and cuts only its detail, and the row's action button
// is not shown without room beside them; Space still runs that action.

import { render, screen, waitFor, within } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import type { JobState, JobView } from "../engine/rpc.gen";
import { SCENARIOS } from "../preview/scenario";
import { mountMainWindow } from "../testing/mainWindow";
import { person } from "../testing/user";
import type { ColumnKey } from "./columns";
import { JobRow } from "./JobRow";
import type { Row } from "./table";

const WIDE: Record<ColumnKey, number> = { name: 200, size: 76, progress: 120, speed: 84, eta: 64, state: 216, added: 88, connections: 104, checksum: 112 };
const NARROWEST: Record<ColumnKey, number> = { ...WIDE, name: 112, progress: 48, state: 140 };

function mountRow(state: JobState, widths: Record<ColumnKey, number>, job: Partial<JobView> = {}) {
  const row: Row = { job: { id: "j1", name: "a.bin", state, completedBytes: 30, totalBytes: 100, ...job } as JobView, speed: 0, connections: 0, revision: 0 };
  const { container } = render(() => (
    <JobRow
      row={row}
      columns={["name", "progress", "state"]}
      widthOf={(key) => widths[key]}
      index={0}
      height={36}
      isSelected={true}
      isOutside={false}
      isDimmed={false}
      now={0}
      sizeBase={1000}
      onPointer={() => undefined}
      onContextMenu={() => undefined}
      onAction={() => undefined}
      onActivate={() => undefined}
    />
  ));
  return container;
}

describe("a row as the list narrows", () => {
  it("shows Progress's percentage with room for it, and its bar alone without", () => {
    const wide = mountRow("active", WIDE);
    const narrow = mountRow("active", NARROWEST);

    expect(wide.querySelector(".cell.progress .numeric")?.textContent).toBe("30%");
    expect(narrow.querySelector(".cell.progress .numeric")).toBeNull();
    expect(narrow.querySelector(".cell.progress .bw-progress")).not.toBeNull();
  });

  it("keeps the state's word apart from its detail, with the whole line as the tooltip and the cell's text", () => {
    const cell = mountRow("paused", NARROWEST, { pausedReason: "queue" }).querySelector(".cell.state") as HTMLElement;

    expect(cell.querySelector(".state-word")?.textContent).toBe("Paused");
    expect(cell.querySelector(".state-detail")?.textContent?.trim()).toBe("· queue paused");
    expect(cell.querySelector(".label")?.getAttribute("title")).toBe("Paused · queue paused");
    expect(cell.textContent?.replace(/\s+/g, " ")).toBe("Paused · queue paused");
  });

  it("shows the row's action button with room beside the state, and not without (P-173)", () => {
    expect(within(mountRow("active", WIDE)).queryByRole("button", { name: "Pause" })).not.toBeNull();
    expect(within(mountRow("active", NARROWEST)).queryByRole("button", { name: "Pause" })).toBeNull();
  });
});

/** A list the window gives 300 px, as at 800 px with the detail pane open. */
class NarrowObserver {
  constructor(private readonly told: () => void) {}
  observe(target: Element): void {
    Object.defineProperty(target, "clientWidth", { configurable: true, value: 300 });
    queueMicrotask(this.told);
  }
  unobserve(): void {}
  disconnect(): void {}
}

describe("the narrowest list", () => {
  it("shows no row action button, and Space still runs the action", async () => {
    await mountMainWindow(SCENARIOS.all, () => vi.stubGlobal("ResizeObserver", NarrowObserver));
    const user = person();
    const grid = screen.getByRole("grid", { name: "Downloads" });
    const downloading = within(grid).getAllByRole("row").find((row) => row.textContent?.includes("Downloading")) as HTMLElement;
    const id = downloading.id;

    await user.click(downloading);
    expect(within(downloading).queryByRole("button", { name: "Pause" })).toBeNull();
    await user.keyboard(" ");

    await waitFor(() => expect(document.getElementById(id)?.querySelector(".state-word")?.textContent).toBe("Paused"));
  });
});
