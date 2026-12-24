import { render, screen } from "@solidjs/testing-library";
import { describe, expect, it } from "vitest";

import { message } from "../i18n";
import { Value } from "./Value";

describe("a value on its own", () => {
  it("takes its direction from its own text, and a link reads left to right", () => {
    render(() => (
      <p>
        <Value>تقرير.pdf</Value> <Value kind="link">https://example.com/a</Value>
      </p>
    ));

    expect(screen.getByText("تقرير.pdf").getAttribute("dir")).toBe("auto");
    expect(screen.getByText("https://example.com/a").getAttribute("dir")).toBe("ltr");
  });

  it("shows markup in a value or a message's argument as text", () => {
    const { container } = render(() => (
      <p>
        <Value>{"<b>name</b>"}</Value> {message("engine-started-with-default-settings", { file: "<i>x</i>.toml" })}
      </p>
    ));

    expect(container.querySelector("b, i")).toBeNull();
    expect(container.textContent).toBe("<b>name</b> Started with default settings. Your previous settings were saved as \u2068<i>x</i>.toml\u2069.");
  });
});
