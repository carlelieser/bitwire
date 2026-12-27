import { describe, expect, it } from "vitest";

import type { JobErrorView } from "../engine/rpc.gen";
import { problem } from "./model";

const SENTENCE = "Your proxy may be the one refusing.";
const FORBIDDEN: JobErrorView = { kind: "link_expired", message: "files.example.com answered 403 Forbidden", httpStatus: 403 };

const failed = (input: string, error: JobErrorView, isProxyManual?: boolean) => problem({ state: "failed", input, error }, 1000, { isProxyManual });

describe("the alert of a 403 through a manual proxy", () => {
  it("adds the proxy's sentence after the 403 text on an http link, keeping Update link (X1)", () => {
    expect(failed("http://files.example.com/a.iso", FORBIDDEN, true)).toEqual({
      text: `The link no longer works. ${SENTENCE}`,
      action: { label: "Update link…", does: "updateLink" },
    });
  });

  it("adds nothing on an https link (X2)", () => {
    expect(failed("https://files.example.com/a.iso", FORBIDDEN, true)?.text).toBe("The link no longer works.");
  });

  it("adds nothing while the proxy mode is not manual, or not known yet (X3)", () => {
    expect(failed("http://files.example.com/a.iso", FORBIDDEN, false)?.text).toBe("The link no longer works.");
    expect(failed("http://files.example.com/a.iso", FORBIDDEN, undefined)?.text).toBe("The link no longer works.");
  });

  it("reads the status, not the message: a reworded 403 still adds the sentence, and a 403 in the text alone does not", () => {
    const reworded: JobErrorView = { kind: "link_expired", message: "The server refused the request.", httpStatus: 403 };
    const textOnly: JobErrorView = { kind: "link_expired", message: "files.example.com answered 403 Forbidden" };

    expect(failed("http://files.example.com/a.iso", reworded, true)?.text).toBe(`The link no longer works. ${SENTENCE}`);
    expect(failed("http://files.example.com/a.iso", textOnly, true)?.text).toBe("The link no longer works.");
  });

  it("adds the sentence for a 403 of any kind, not only link_expired (P-154)", () => {
    const unavailable: JobErrorView = { kind: "http_status", message: "files.example.com answered 403 Forbidden", httpStatus: 403 };

    expect(failed("http://files.example.com/a.iso", unavailable, true)?.text).toBe(`files.example.com answered 403 Forbidden ${SENTENCE}`);
  });

  it("leaves every other failure as it was, on an http link through a manual proxy (X6)", () => {
    const gone: JobErrorView = { kind: "link_expired", message: "files.example.com answered 410 Gone", httpStatus: 410 };
    const missing: JobErrorView = { kind: "no_source", message: "files.example.com answered 404 Not Found", httpStatus: 404 };

    expect(failed("http://files.example.com/a.iso", gone, true)?.text).toBe("The link no longer works.");
    expect(failed("http://files.example.com/a.iso", missing, true)?.text).toBe("The link no longer works.");
    expect(failed("http://files.example.com/a.iso", { kind: "link_expired" }, true)?.text).toBe("The link no longer works.");
  });
});
