import { render, screen } from "@solidjs/testing-library";
import { createSignal } from "solid-js";
import { describe, expect, it } from "vitest";

import { FieldMessage } from "./FieldMessage";

describe("a field's message", () => {
  it("is an alert for a problem, and plain text for a hint or a warning", () => {
    render(() => (
      <>
        <FieldMessage id="a" severity="danger" text="Enter a name." />
        <FieldMessage id="b" severity="info" text="Default folder" />
        <FieldMessage id="c" severity="warning" text="Almost full" />
      </>
    ));

    expect(screen.getByRole("alert").textContent).toBe("Enter a name.");
    expect(screen.getAllByRole("alert")).toHaveLength(1);
    expect(screen.getByText("Default folder").getAttribute("role")).toBeNull();
    expect(screen.getByText("Almost full").getAttribute("role")).toBeNull();
  });

  it("keeps one alert while its words change, so only a change is read", () => {
    const [text, setText] = createSignal("Enter a name.");
    render(() => <FieldMessage id="a" severity="danger" text={text()} />);
    const alert = screen.getByRole("alert");

    setText("Use at most 64 characters.");

    expect(screen.getByRole("alert")).toBe(alert);
    expect(alert.textContent).toBe("Use at most 64 characters.");
  });

  it("makes a new alert when a hint becomes a problem, and drops it when the problem goes", () => {
    const [severity, setSeverity] = createSignal<"info" | "danger">("info");
    render(() => <FieldMessage id="a" severity={severity()} text="Same words" />);
    expect(screen.queryByRole("alert")).toBeNull();

    setSeverity("danger");
    expect(screen.getByRole("alert").textContent).toBe("Same words");

    setSeverity("info");
    expect(screen.queryByRole("alert")).toBeNull();
  });
});
