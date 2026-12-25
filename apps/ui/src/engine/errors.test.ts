import { describe, expect, it } from "vitest";

import failures from "../../../desktop/tests/fixtures/call_failures.json";
import { callError, endSentence, EngineError, engineData, isOutcomeUnknown, LinkError, reasonOf, withoutStop } from "./errors";

describe("callError", () => {
  it("keeps the engine's code, message, and data as sent", () => {
    const sent = { code: 1103, message: "job j1 already downloads this", data: { kind: "duplicate" as const, jobId: "j1" } };

    const error = callError({ kind: "engine", error: sent });

    expect(error).toBeInstanceOf(EngineError);
    expect(error).toMatchObject({ code: 1103, message: sent.message, data: sent.data });
    expect(engineData(error)).toEqual(sent.data);
  });

  it("words a call that never got the engine's answer", () => {
    expect(reasonOf(callError({ kind: "notConnected" }))).toBe("Bitwire isn't connected to the engine.");
    expect(reasonOf(callError({ kind: "closed", cause: "broken pipe (os error 32)" }))).toBe("The engine connection closed: broken pipe (os error 32).");
    expect(reasonOf(callError({ kind: "badReply", cause: "missing field `jobs`" }))).toBe("The engine's reply made no sense: missing field `jobs`.");
    expect(callError({ kind: "notConnected" })).toBeInstanceOf(LinkError);
  });

  it("knows a call lost with its connection may have been done, as the shell says (P-122)", () => {
    const lost = callError({ kind: "closed", cause: "reset", generation: 2, outcome: "unknown" }, 2);
    const refused = callError({ kind: "engine", error: { code: 1104, message: "No job has that id." }, generation: 2 }, 2);

    expect(isOutcomeUnknown(lost)).toBe(true);
    expect(isOutcomeUnknown(callError({ kind: "closed", cause: "reset", generation: 2 }, 2))).toBe(false);
    expect(isOutcomeUnknown(callError({ kind: "notConnected", generation: 0 }, 2))).toBe(false);
    expect(isOutcomeUnknown(refused)).toBe(false);
    expect(isOutcomeUnknown(new Error("unknown"))).toBe(false);
  });

  it("takes a malformed or unknown failure for a reply that made no sense", () => {
    const rejections = [{ kind: "engine" }, { kind: "engine", error: { message: "no code" } }, { kind: "closed" }, { kind: "lost", cause: "x" }, 42, null];

    const texts = rejections.map((rejection) => reasonOf(callError(rejection)));

    expect(texts).toEqual([
      'The engine\'s reply made no sense: {"kind":"engine"}.',
      'The engine\'s reply made no sense: {"kind":"engine","error":{"message":"no code"}}.',
      'The engine\'s reply made no sense: {"kind":"closed"}.',
      'The engine\'s reply made no sense: {"kind":"lost","cause":"x"}.',
      "The engine's reply made no sense: 42.",
      "The engine's reply made no sense: null.",
    ]);
  });

  it("words each failure as the shell's own messages do (apps/desktop/tests/call_failure.rs)", () => {
    expect(failures.map(({ failure }) => reasonOf(callError(failure)))).toEqual(failures.map(({ text }) => text));
  });

  it("passes on what is not the shell's call failure", () => {
    const thrown = new Error("command engine_call not allowed");

    expect(callError(thrown)).toBe(thrown);
    expect(callError("plain text")).toBe("plain text");
  });
});

describe("reasonOf", () => {
  const refused = (message: string) => new EngineError({ code: 1104, message, data: { kind: "invalid_input" } });

  it("shows the engine's message exactly as it was sent", () => {
    const messages = [
      "retry.base is longer than retry.cap",
      "tls.insecure_hosts lists *.example.com, which is a pattern",
      "https://a.example/file.zip answered 404 Not Found",
      "/etc/bitwire/config.toml: connections.per_job must be from 1 to 32",
      "a file named b.zip already exists in this folder",
      "link expired",
    ];

    expect(messages.map((message) => reasonOf(refused(message)))).toEqual(messages);
  });

  it("shows the shell's own text as written, and says so when there is none", () => {
    expect(reasonOf("Bitwire can't find its folders.")).toBe("Bitwire can't find its folders.");
    expect(reasonOf(refused(""))).toBe("The engine gave no reason.");
    expect(reasonOf(undefined)).toBe("The engine gave no reason.");
  });
});

describe("withoutStop", () => {
  it("takes off one closing period, so the message's own is the only one", () => {
    expect(withoutStop("disk gone")).toBe("disk gone");
    expect(withoutStop("No space left.")).toBe("No space left");
    expect(withoutStop("Wait...")).toBe("Wait..");
  });
});

describe("endSentence", () => {
  it("ends a reason with one period", () => {
    expect(endSentence("disk gone")).toBe("disk gone.");
    expect(endSentence("No space left.")).toBe("No space left.");
  });
});
