import { fireEvent, render, screen } from "@solidjs/testing-library";
import { describe, expect, it, vi } from "vitest";

import { FakeEngine } from "../preview/engine";
import { SCENARIOS } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";
import { describedBy } from "../testing/described";
import { settingsOf } from "../testing/engineSettings";
import { person } from "../testing/user";
import { FolderSetting } from "./EngineFields";

describe("the download folder setting under an input method", () => {
  it("applies the typed folder on an ordinary Enter and not on the Enter that ends a composition", async () => {
    const transport = new FakeTransport(new FakeEngine(SCENARIOS.all, 1_800_000_000), { kind: "up" });
    await transport.connect();
    const settings = settingsOf(transport);
    await vi.advanceTimersByTimeAsync(0);
    render(() => <FolderSetting engine={settings} label="Download folder" chooseFolder={async () => null} />);
    const field = screen.getByLabelText("Download folder") as HTMLInputElement;
    await person().clear(field);
    await person().type(field, "not-a-full-path");

    fireEvent.keyDown(field, { key: "Enter", isComposing: true });
    fireEvent.keyDown(field, { key: "Enter", keyCode: 229 });
    expect(screen.queryByText(/Enter a full folder path/)).toBeNull();

    fireEvent.keyDown(field, { key: "Enter" });
    await vi.advanceTimersByTimeAsync(0);
    expect(screen.getByText("Enter a full folder path.")).toBeTruthy();
  });

  it("words a folder the engine refuses without the setting's key", async () => {
    const transport = new FakeTransport(new FakeEngine(SCENARIOS.all, 1_800_000_000), { kind: "up" });
    await transport.connect();
    const settings = settingsOf(transport);
    await vi.advanceTimersByTimeAsync(0);
    render(() => <FolderSetting engine={settings} label="Download folder" chooseFolder={async () => null} />);
    const field = screen.getByLabelText("Download folder");
    await person().clear(field);

    await person().type(field, "/Users/preview/missing[Enter]");
    await vi.advanceTimersByTimeAsync(0);

    expect(screen.getByText("Choose a folder that exists and that Bitwire can save to.")).toBeTruthy();
    expect(screen.queryByText(/storage\.default_dir/)).toBeNull();
  });

  it("keeps a refused folder with the reason until it is edited, and Esc restores the saved folder", async () => {
    const transport = new FakeTransport(new FakeEngine(SCENARIOS.all, 1_800_000_000), { kind: "up" });
    await transport.connect();
    const settings = settingsOf(transport);
    await vi.advanceTimersByTimeAsync(0);
    render(() => <FolderSetting engine={settings} label="Download folder" chooseFolder={async () => null} />);
    const field = screen.getByLabelText("Download folder") as HTMLInputElement;
    const saved = field.value;
    const reason = "Choose a folder that exists and that Bitwire can save to.";
    await person().clear(field);
    await person().type(field, "/Users/preview/missing[Enter]");
    await vi.advanceTimersByTimeAsync(0);

    expect(field.value).toBe("/Users/preview/missing");
    expect(screen.getByText(reason)).toBeTruthy();

    await person().type(field, "x");
    expect(screen.queryByText(reason)).toBeNull();
    await person().type(field, "[Enter]");
    await vi.advanceTimersByTimeAsync(0);
    expect(screen.getByText(reason)).toBeTruthy();
    expect(field.value).toBe("/Users/preview/missingx");

    await person().keyboard("[Escape]");
    expect(field.value).toBe(saved);
    expect(screen.queryByText(reason)).toBeNull();
  });

  it("says the system's folder can't be used while no folder is set, as an info message", async () => {
    const transport = new FakeTransport(new FakeEngine(SCENARIOS["system-folder-unreadable"], 1_800_000_000), { kind: "up" });
    await transport.connect();
    const settings = settingsOf(transport);
    await vi.advanceTimersByTimeAsync(0);
    render(() => <FolderSetting engine={settings} label="Download folder" chooseFolder={async () => null} />);

    const field = screen.getByLabelText("Download folder") as HTMLInputElement;
    expect(field.value).toBe("");
    expect(screen.getByText("Your system's download folder has characters in its name that Bitwire can't read. Choose a folder for this download, or set one in Settings → General.")).toBeTruthy();

    await person().type(field, "/Users/preview/Elsewhere");
    expect(screen.queryByText(/Your system's download folder/)).toBeNull();
  });

  it("says under the field that a picked folder's path isn't valid text, keeps the folder in effect, and sends nothing (#617, P-146)", async () => {
    const transport = new FakeTransport(new FakeEngine(SCENARIOS.all, 1_800_000_000), { kind: "up" });
    await transport.connect();
    const settings = settingsOf(transport);
    await vi.advanceTimersByTimeAsync(0);
    render(() => <FolderSetting engine={settings} label="Download folder" chooseFolder={async () => ({ kind: "not_unicode" })} />);
    const field = screen.getByLabelText("Download folder") as HTMLInputElement;
    const before = field.value;

    await person().click(screen.getByRole("button", { name: "Choose…" }));
    await vi.advanceTimersByTimeAsync(0);

    expect(describedBy(field)).toContain(PICK_NOT_UNICODE);
    expect(field.value).toBe(before);
    expect(settings.view()?.["storage.default_dir"]).toBe(before);

    await person().type(field, "x");
    expect(screen.queryByText(PICK_NOT_UNICODE)).toBeNull();
  });
});

const PICK_NOT_UNICODE = "This folder's name, or the name of a folder above it, has characters Bitwire can't read. Choose another folder, or rename it.";
