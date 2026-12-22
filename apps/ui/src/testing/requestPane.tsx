import { render } from "@solidjs/testing-library";
import { createSignal } from "solid-js";

import { Tabs } from "../components";
import { EngineApi, type JobView, type RequestView } from "../engine/rpc.gen";
import type { Row } from "../jobs/table";
import { refused } from "../preview/refusals";
import { RequestTab } from "../detail/RequestTab";
import { job } from "../sidebar/fixtures";
import { settleReads } from "./user";

export const SAVED: RequestView = { headerNames: ["Authorization"], cookies: { count: 2, names: ["session", "theme"] }, userAgent: "Mozilla/5.0", referrerOrigin: "https://example.com" };
export const OTHER: RequestView = { headerNames: ["X-Token"] };

/** An engine holding `views` by job id; the keychain answers with `keychain.failure` while it is set, and an answer waits for `release` while `isHeld` is. */
export function engine(views: Record<string, RequestView>) {
  const reads: unknown[] = [];
  const keychain: { failure?: "credentials_unavailable" | "credentials_unreadable"; isHeld?: boolean } = {};
  const waiting: (() => void)[] = [];
  const answer = (id: string): Promise<unknown> => {
    if (keychain.failure !== undefined) {
      const detail = keychain.failure;
      return Promise.reject(refused({ kind: "storage", error: { kind: "storage", detail } }, "the credential store could not be reached"));
    }
    return Promise.resolve({ request: views[id] ?? {} });
  };
  const api = new EngineApi({
    call: (_method, params) => {
      const { id } = params as { id: string };
      reads.push(params);
      if (keychain.isHeld !== true) {
        return answer(id);
      }
      return new Promise((resolve, reject) => waiting.push(() => answer(id).then(resolve, reject)));
    },
  });
  const release = async () => {
    keychain.isHeld = false;
    waiting.splice(0).forEach((answerNow) => answerNow());
    await settleReads();
  };
  return { api, reads, keychain, release };
}

export const rowOf = (data: JobView): Row => ({ job: data, speed: 0, connections: 0, revision: 0 });
export const paused = (id = "j1") => job(id, { state: "paused" });

interface Hosted {
  api: EngineApi;
  row: () => Row;
  isConnected?: boolean;
  onEdit?: () => void;
}

export function Pane(props: Hosted) {
  return <RequestTab api={props.api} row={props.row()} isConnected={props.isConnected ?? true} onEdit={props.onEdit ?? (() => undefined)} />;
}

export function tabbed(api: EngineApi) {
  const [tab, setTab] = createSignal<"overview" | "request">("overview");
  render(() => (
    <Tabs
      label="Details"
      value={tab()}
      onChange={setTab}
      tabs={[
        { value: "overview", label: "Overview", content: () => <p>Overview text</p> },
        { value: "request", label: "Request", content: () => <Pane api={api} row={() => rowOf(paused())} /> },
      ]}
    />
  ));
}
