// One read on the wire at a time: a read that is started while another is
// still waiting for its answer starts when that answer arrives.

import type { EngineApi } from "../engine/rpc.gen";
import { type RequestListener, watchRequest } from "./requestFeed";

export type RequestWatch = (id: string, listener: RequestListener) => () => void;

/** Starts reads of `api`, one at a time. A stopped read's answer is still waited for, never reported. */
export function createRequestWatch(api: EngineApi): RequestWatch {
  let wire: Promise<unknown> | undefined;
  const tracked: Pick<EngineApi, "jobGet"> = {
    jobGet: (params) => {
      const call = api.jobGet(params);
      const answered = call.then(
        () => undefined,
        () => undefined,
      );
      wire = answered;
      void answered.then(() => {
        wire = wire === answered ? undefined : wire;
      });
      return call;
    },
  };
  return (id, listener) => {
    let isCancelled = false;
    let stop: (() => void) | undefined;
    const start = () => {
      stop = isCancelled ? undefined : watchRequest(tracked, id, listener);
    };
    if (wire === undefined) {
      start();
    } else {
      void wire.then(start);
    }
    return () => {
      isCancelled = true;
      stop?.();
    };
  };
}
