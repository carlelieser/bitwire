import { cleanup, render } from "@solidjs/testing-library";
import { afterEach, describe, expect, it } from "vitest";

import { sentence } from "../i18n";
import { Prose } from "./Prose";

afterEach(cleanup);

const MARKS = /[\u200E\u200F\u2066-\u2069]/u;

describe("a value in a sentence", () => {
  it("keeps its direction run, in a left-to-right sentence and in a right-to-left one, as an isolating element", () => {
    const { container } = render(() => (
      <>
        <p id="ltr">
          <Prose text={sentence("engine-started-with-default-settings", { file: "تقرير.toml" })} />
        </p>
        <p id="rtl" dir="rtl">
          <Prose text={sentence("engine-started-with-default-settings", { file: "report.toml" })} />
        </p>
      </>
    ));

    for (const [id, value] of [["ltr", "تقرير.toml"], ["rtl", "report.toml"]] as const) {
      const paragraph = container.querySelector(`#${id}`) as HTMLElement;
      expect([...paragraph.querySelectorAll("bdi")].map((run) => run.textContent)).toEqual([value]);
      expect(MARKS.test(paragraph.textContent ?? "")).toBe(false);
    }
  });

  it("holds a value's text as text, whatever it holds", () => {
    const { container } = render(() => <Prose text={sentence("engine-started-with-default-settings", { file: "<i>x</i>.toml" })} />);

    expect(container.querySelector("i")).toBeNull();
    expect(container.querySelector("bdi")?.textContent).toBe("<i>x</i>.toml");
  });

  it("is plain text, with no element of its own, when it is plain text", () => {
    const { container } = render(() => <Prose text="Paused." />);

    expect(container.innerHTML).toBe("Paused.");
  });
});
