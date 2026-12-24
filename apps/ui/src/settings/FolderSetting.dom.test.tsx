import { fireEvent, render, screen } from "@solidjs/testing-library";
import { createRoot } from "solid-js";
import { describe, expect, it, vi } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { person } from "../testing/user";
import { createEngineSettings } from "./engine";
import { FolderSetting } from "./EngineFields";

describe("the download folder setting under an input method", () => {
  it("applies the typed folder on an ordinary Enter and not on the Enter that ends a composition", async () => {
    const transport = new FakeTransport(new FakeEngine(SCENARIOS.all, 1_800_000_000), { kind: "up" });
    await transport.connect();
    const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
    await vi.advanceTimersByTimeAsync(0);
    render(() => <FolderSetting engine={settings} label="Download folder" chooseFolder={async () => null} />);
    const field = screen.getByLabelText("Download folder") as HTMLInputElement;
    await person().clear(field);
    await person().type(field, "not-a-full-path");

    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    fireEvent.keyDown(field, { key: "Enter", keyCode: 229 });
    expect(screen.queryByText(/Enter a full folder path/)).toBeNull();

    fireEvent.keyDown(field, { key: "Enter" });
    expect(screen.getByText(/Enter a full folder path/)).toBeTruthy();
  });

  it("words a folder the engine refuses without the setting's key", async () => {
    const transport = new FakeTransport(new FakeEngine(SCENARIOS.all, 1_800_000_000), { kind: "up" });
    await transport.connect();
    const settings = createRoot(() => createEngineSettings(new EngineApi(transport), transport, () => true));
    await vi.advanceTimersByTimeAsync(0);
    render(() => <FolderSetting engine={settings} label="Download folder" chooseFolder={async () => null} />);
    const field = screen.getByLabelText("Download folder");
    await person().clear(field);

    await person().type(field, "/Users/preview/missing[Enter]");
    await vi.advanceTimersByTimeAsync(0);

    expect(screen.getByText("Choose a folder that exists and that Bitwire can save to.")).toBeTruthy();
    expect(screen.queryByText(/storage\.default_dir/)).toBeNull();
  });
});
