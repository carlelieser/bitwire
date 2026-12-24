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

/** What the test makes of the fake's reply to a call, such as a page cut short; `send` asks the fake itself, unrecorded. */
export type Reply = (call: Call, reply: unknown, send: (method: string, params: unknown) => Promise<unknown>) => unknown;

const asSent: Reply = (_call, reply) => reply;

export async function fakeApi(scenario: ScenarioName, intercept: Intercept = () => undefined, reply: Reply = asSent) {
  const engine = new FakeEngine(SCENARIOS[scenario], NOW);
  const transport = new FakeTransport(engine, SCENARIOS[scenario].connection);
  await transport.connect();
  const calls: Call[] = [];
  const send = (method: string, params: unknown) => transport.call(method, params);
  const api = new EngineApi({
    call: (method, params) => {
      calls.push([method, params]);
      const failure = intercept(method, params);
      if (failure !== undefined) {
        return Promise.reject(failure);
      }
      // Without a hook the reply comes as soon as the fake's, as tests that count turns expect.
      return reply === asSent ? send(method, params) : send(method, params).then((answer) => reply([method, params], answer, send));
    },
  });
  return { api, calls, transport, engine };
}
