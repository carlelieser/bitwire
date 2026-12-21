// What brings text to the add dialog in a window with the job list: keys,
// paste, drops, and the shell's requests (FEATURES §5 "Add dialog").

import type { EngineApi } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import { createDropTarget } from "./drop";
import type { FindJob } from "./entries";
import { receiveAddRequests } from "./incoming";
import { routeToAdd } from "./quick";
import { createAddSession } from "./session";
import { createAddTriggers } from "./triggers";

export interface AddFlowDeps {
  api: EngineApi;
  shell: Pick<Shell, "onAddDownload" | "takeAddText">;
  findJob: FindJob;
  isMac: boolean;
  isSkipping: () => boolean;
}

export function createAddFlow(deps: AddFlowDeps) {
  const session = createAddSession();
  const route = routeToAdd({ api: deps.api, session, findJob: deps.findJob, isSkipping: deps.isSkipping, storage: localStorage });
  createAddTriggers(session, deps.isMac, route);
  receiveAddRequests(deps.shell, (text) => (text === "" ? session.offer(text) : route(text)));
  return { session, route, isDropOver: createDropTarget(route) };
}
