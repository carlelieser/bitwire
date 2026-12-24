/** A small own wrapper over the two WebExtension namespaces; no polyfill (A-102 A1). */

export interface NativePort {
  postMessage(message: unknown): void;
  disconnect(): void;
  onMessage(listener: (message: unknown) => void): void;
  /** The reason is the browser's message, absent when the port closed cleanly. */
  onDisconnect(listener: (reason: string | undefined) => void): void;
}

export interface BrowserApi {
  connectNative(host: string): NativePort;
}

interface RawError {
  message?: string;
}

interface RawEvent<Listener> {
  addListener(listener: Listener): void;
}

interface RawPort {
  postMessage(message: unknown): void;
  disconnect(): void;
  onMessage: RawEvent<(message: unknown) => void>;
  onDisconnect: RawEvent<(port: RawPort) => void>;
  error?: RawError | null;
}

interface RawNamespace {
  runtime: {
    connectNative(host: string): RawPort;
    lastError?: RawError | null;
  };
}

export interface RawGlobals {
  browser?: RawNamespace;
  chrome?: RawNamespace;
}

function wrapPort(raw: RawPort, runtime: RawNamespace["runtime"]): NativePort {
  return {
    postMessage: (message) => raw.postMessage(message),
    disconnect: () => raw.disconnect(),
    onMessage: (listener) => raw.onMessage.addListener(listener),
    onDisconnect: (listener) =>
      // Chromium reports the reason in runtime.lastError, valid only inside the event; Firefox on the port.
      raw.onDisconnect.addListener((port) => listener(port.error?.message ?? runtime.lastError?.message)),
  };
}

export function createBrowserApi(namespace: RawNamespace): BrowserApi {
  return {
    connectNative: (host) => wrapPort(namespace.runtime.connectNative(host), namespace.runtime),
  };
}

/** `browser` where it exists (Firefox), else `chrome`; both give promises in MV3. */
export function resolveBrowserApi(scope: RawGlobals): BrowserApi {
  const namespace = scope.browser ?? scope.chrome;
  if (namespace === undefined) throw new Error("resolve the browser API: no browser or chrome namespace");
  return createBrowserApi(namespace);
}
