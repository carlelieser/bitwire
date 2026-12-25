import { createRoot } from "solid-js";
import { describe, expect, it } from "vitest";

import { receiveAddRequests } from "./incoming";

function shell(waiting: string, isFromStart = false) {
  let pending = waiting;
  const listeners = new Set<() => void>();
  return {
    request: () => listeners.forEach((listener) => listener()),
    send: (text: string) => (pending = text),
    source: {
      onAddDownload: (listener: () => void) => (listeners.add(listener), () => void listeners.delete(listener)),
      takeAddText: () => {
        const text = pending;
        pending = "";
        return Promise.resolve({ text, isFromStart });
      },
    },
  };
}

function received(source: ReturnType<typeof shell>["source"]) {
  const texts: string[] = [];
  const starts: boolean[] = [];
  const receive = (text: string, isFromStart: boolean) => (texts.push(text), starts.push(isFromStart));
  const dispose = createRoot((stop) => (receiveAddRequests(source, receive), stop));
  return { texts, starts, dispose };
}

const flush = () => Promise.resolve().then(() => undefined);

describe("receiveAddRequests", () => {
  it("receives the text that waited for the window to start", async () => {
    const { texts } = received(shell("https://a.example/one.iso").source);

    await flush();

    expect(texts).toEqual(["https://a.example/one.iso"]);
  });

  it("receives nothing at the start when nothing waited", async () => {
    const { texts } = received(shell("").source);

    await flush();

    expect(texts).toEqual([]);
  });

  it("receives a request even when it brings no text, since the request is to open the dialog", async () => {
    const tray = shell("");
    const { texts } = received(tray.source);
    await flush();

    tray.request();
    await flush();

    expect(texts).toEqual([""]);
  });

  it("stops listening when the window is gone", async () => {
    const tray = shell("");
    const { texts, dispose } = received(tray.source);
    await flush();

    dispose();
    tray.send("https://a.example/two.iso");
    tray.request();
    await flush();

    expect(texts).toEqual([]);
  });

  it("says when a start of the app gave the text", async () => {
    const { texts, starts } = received(shell("https://a.example/one.iso", true).source);

    await flush();

    expect(texts).toEqual(["https://a.example/one.iso"]);
    expect(starts).toEqual([true]);
  });
});
