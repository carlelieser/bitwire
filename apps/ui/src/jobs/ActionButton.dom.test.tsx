import { render } from "@solidjs/testing-library";
import { FolderOpen, Pause, Play, RotateCcw } from "lucide-solid";
import type { Component } from "solid-js";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import type { JobState, JobView } from "../engine/rpc.gen";
import { ActionButton } from "./JobRow";
import type { Row } from "./table";

type IconComponent = Component<{ size: number; "stroke-width": number }>;

const row = (state: JobState): Row => ({ job: { id: "j1", name: "a.bin", state } as JobView, speed: 0, connections: 0, revision: 0 });

/** The markup an icon draws, as the button draws it. */
function drawn(Icon: IconComponent): string {
  const { container, unmount } = render(() => <Icon size={16} stroke-width={1.75} />);
  const markup = container.innerHTML;
  unmount();
  return markup;
}

function mountButton(first: JobState) {
  const [current, setCurrent] = createSignal(row(first));
  const { container } = render(() => <ActionButton row={current()} onAction={() => undefined} />);
  const button = () => container.querySelector("button") as HTMLButtonElement;
  const icon = () => button().innerHTML;
  return { button, icon, change: (state: JobState) => setCurrent(row(state)) };
}

describe("a row's action button", () => {
  it("draws the icon of its label each time the action changes in place", () => {
    const view = mountButton("active");
    expect(view.button().getAttribute("aria-label")).toBe("Pause");
    expect(view.icon()).toBe(drawn(Pause));

    view.change("paused");
    expect(view.button().getAttribute("aria-label")).toBe("Resume");
    expect(view.icon()).toBe(drawn(Play));

    view.change("active");
    expect(view.button().getAttribute("aria-label")).toBe("Pause");
    expect(view.icon()).toBe(drawn(Pause));

    view.change("failed");
    expect(view.button().getAttribute("aria-label")).toBe("Retry");
    expect(view.icon()).toBe(drawn(RotateCcw));

    view.change("active");
    view.change("complete");
    expect(view.button().getAttribute("aria-label")).toBe("Reveal");
    expect(view.icon()).toBe(drawn(FolderOpen));
  });
});
