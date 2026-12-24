// An `EngineApi` over the preview's fake engine that records every call, for
// tests of forms against the engine's own refusals.

import { EngineApi } from "../engine/rpc.gen";
import { FakeEngine } from "../preview/engine";
import { SCENARIOS, type ScenarioName } from "../preview/scenario";
import { FakeTransport } from "../preview/transport";

const NOW = 1_800_000_000;

export type Call = [method: string, params: unknown];

/** A call the test makes the engine refuse in its own way, ahead of the fake. */
export type Intercept = (method: string, params: unknown) => Error | undefined;

export async function fakeApi(scenario: ScenarioName, intercept: Intercept = () => undefined) {
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, SCENARIOS[scenario].connection);
  await transport.connect();
  const calls: Call[] = [];
  const api = new EngineApi({
    call: (method, params) => {
      calls.push([method, params]);
      const failure = intercept(method, params);
      return failure === undefined ? transport.call(method, params) : Promise.reject(failure);
    },
  });
  return { api, calls, transport, engine };
}
