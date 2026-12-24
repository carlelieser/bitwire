import { describe, expect, it } from "vitest";

import { createBrowserApi, resolveBrowserApi, type RawGlobals } from "./api.ts";

type Namespace = NonNullable<RawGlobals["browser"]>;
type RawPort = ReturnType<Namespace["runtime"]["connectNative"]>;

class FakePort implements RawPort {
  readonly posted: unknown[] = [];
  disconnected = false;
  error: { message?: string } | null | undefined;
  private readonly messageListeners: Array<(message: unknown) => void> = [];
  private readonly disconnectListeners: Array<(port: RawPort) => void> = [];
  readonly onMessage = { addListener: (fn: (message: unknown) => void) => void this.messageListeners.push(fn) };
  readonly onDisconnect = { addListener: (fn: (port: RawPort) => void) => void this.disconnectListeners.push(fn) };

  postMessage(message: unknown): void {
    this.posted.push(message);
  }
  disconnect(): void {
    this.disconnected = true;
  }
  receive(message: unknown): void {
    for (const fn of this.messageListeners) fn(message);
  }
  close(): void {
    for (const fn of this.disconnectListeners) fn(this);
  }
}

function namespaceFor(port: FakePort): Namespace & { hosts: string[]; runtime: { lastError?: { message?: string } | null } } {
  const hosts: string[] = [];
  return {
    hosts,
    runtime: {
      connectNative(host: string) {
        hosts.push(host);
        return port;
      },
    },
  };
}

describe("createBrowserApi", () => {
  it("connects to the named host", () => {
    const port = new FakePort();
    const namespace = namespaceFor(port);
    createBrowserApi(namespace).connectNative("bitwire.nmhost");
    expect(namespace.hosts).toEqual(["bitwire.nmhost"]);
  });

  it("forwards posts, messages and disconnect", () => {
    const port = new FakePort();
    const native = createBrowserApi(namespaceFor(port)).connectNative("h");
    const seen: unknown[] = [];
    native.onMessage((message) => seen.push(message));
    native.postMessage({ id: 1 });
    port.receive({ id: 2 });
    native.disconnect();
    expect(port.posted).toEqual([{ id: 1 }]);
    expect(seen).toEqual([{ id: 2 }]);
    expect(port.disconnected).toBe(true);
  });

  it("reports the port's own error (Firefox)", () => {
    const port = new FakePort();
    const native = createBrowserApi(namespaceFor(port)).connectNative("h");
    const reasons: Array<string | undefined> = [];
    native.onDisconnect((reason) => reasons.push(reason));
    port.error = { message: "No such native application h" };
    port.close();
    expect(reasons).toEqual(["No such native application h"]);
  });

  it("reports runtime.lastError read inside the event (Chromium)", () => {
    const port = new FakePort();
    const namespace = namespaceFor(port);
    const native = createBrowserApi(namespace).connectNative("h");
    const reasons: Array<string | undefined> = [];
    native.onDisconnect((reason) => reasons.push(reason));
    namespace.runtime.lastError = { message: "Specified native messaging host not found." };
    port.close();
    expect(reasons).toEqual(["Specified native messaging host not found."]);
  });

  it("reports no reason when the port closes cleanly", () => {
    const port = new FakePort();
    const native = createBrowserApi(namespaceFor(port)).connectNative("h");
    const reasons: Array<string | undefined> = [];
    native.onDisconnect((reason) => reasons.push(reason));
    port.close();
    expect(reasons).toEqual([undefined]);
  });
});

describe("resolveBrowserApi", () => {
  it("uses browser where both namespaces exist (Firefox)", () => {
    const viaBrowser = namespaceFor(new FakePort());
    const viaChrome = namespaceFor(new FakePort());
    resolveBrowserApi({ browser: viaBrowser, chrome: viaChrome }).connectNative("h");
    expect(viaBrowser.hosts).toEqual(["h"]);
    expect(viaChrome.hosts).toEqual([]);
  });

  it("falls back to chrome (Chromium)", () => {
    const viaChrome = namespaceFor(new FakePort());
    resolveBrowserApi({ chrome: viaChrome }).connectNative("h");
    expect(viaChrome.hosts).toEqual(["h"]);
  });

  it("names the operation when neither namespace exists", () => {
    expect(() => resolveBrowserApi({})).toThrow(/resolve the browser API/);
  });
});
