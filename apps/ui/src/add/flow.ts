// What brings text to the add dialog in a window with the job list: keys,
// paste, drops, and the shell's requests (FEATURES §5 "Add dialog").

import type { EngineApi } from "../engine/rpc.gen";
import type { Shell } from "../shell";
import { createDropTarget } from "./drop";
import { receiveAddRequests } from "./incoming";
import { showStartRefusals } from "./refused";
import { routeToAdd } from "./quick";
import type { AddSession } from "./session";
import { createAddSession } from "./session";
import { createAddTriggers } from "./triggers";

export interface AddFlowDeps {
  api: EngineApi;
  shell: Pick<Shell, "onAddDownload" | "takeAddText" | "onStartRefused">;
  isMac: boolean;
  isSkipping: () => boolean;
}

export function createAddFlow(deps: AddFlowDeps) {
  const session = createAddSession();
  const route = routeToAdd({ api: deps.api, session, isSkipping: deps.isSkipping, storage: localStorage });
  createAddTriggers(session, deps.isMac, route);
  receiveAddRequests(deps.shell, offerOrRoute(session, route));
  showStartRefusals(deps.shell);
  return { session, route, isDropOver: createDropTarget(route) };
}

/** What the shell brings: a start's text always opens the dialog, since another program chose it; the person's own goes as a drop does. */
export function offerOrRoute(session: AddSession, route: (text: string) => Promise<void>) {
  return async (text: string, isFromStart: boolean): Promise<void> => {
    if (text === "" || isFromStart) {
      session.offer(text);
      return;
    }
    await route(text);
  };
}
