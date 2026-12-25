// The engine's settings store for a test, in a root that ends with the test.

import { createRoot } from "solid-js";
import { onTestFinished } from "vitest";

import { EngineApi } from "../engine/rpc.gen";
import { createEngineSettings, type EngineSettingsStore } from "../settings/engine";
import type { FakeTransport } from "../preview/transport";

export function settingsOf(transport: FakeTransport): EngineSettingsStore {
  const { settings, dispose } = createRoot((dispose) => ({ dispose, settings: createEngineSettings(new EngineApi(transport), transport, () => true) }));
  onTestFinished(dispose);
  return settings;
}

/** A root of the test's own, disposed with it. */
export function inTestRoot<Value>(build: () => Value): Value {
  const { value, dispose } = createRoot((dispose) => ({ dispose, value: build() }));
  onTestFinished(dispose);
  return value;
}
