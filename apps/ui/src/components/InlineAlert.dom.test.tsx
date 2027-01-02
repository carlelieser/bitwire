import { cleanup, render } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { InlineAlert } from "./InlineAlert";

afterEach(cleanup);

describe("InlineAlert", () => {
  it("fills a status alert after mount and keeps the severity roles", () => {
    const { container } = render(() => (
      <>
        <InlineAlert severity="info">Information</InlineAlert>
        <InlineAlert severity="warning">Warning</InlineAlert>
        <InlineAlert severity="danger">Danger</InlineAlert>
      </>
    ));

    const alerts = [...container.querySelectorAll(".bw-inline-alert")];
    expect(alerts.map((alert) => [alert.getAttribute("role"), alert.textContent])).toEqual([
      ["status", "Information"],
      ["status", "Warning"],
      ["alert", "Danger"],
    ]);
  });
});
