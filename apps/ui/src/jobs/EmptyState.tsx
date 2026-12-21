// A view with no jobs says why (FEATURES §5 "Empty states").

import { Download } from "lucide-solid";
import { Show } from "solid-js";

import { Button } from "../components";
import type { View } from "../sidebar/views";

const STATE_MESSAGES = {
  downloading: "Nothing downloading",
  queued: "Queue is empty",
  waiting: "No downloads waiting to retry",
  paused: "No paused downloads",
  completed: "No completed downloads",
  failed: "No failed downloads",
} as const;

function message(view: View): string {
  switch (view.kind) {
    case "all":
      return "No downloads yet";
    case "state":
      return STATE_MESSAGES[view.state];
    case "queue":
      return "No downloads in this queue";
  }
}

export interface EmptyStateProps {
  view: View;
  hasPaused: boolean;
  onAdd: () => void;
  onResumeAll: () => void;
}

export function EmptyState(props: EmptyStateProps) {
  return (
    <div class="empty-state">
      <Download size={20} stroke-width={1.75} aria-hidden={true} />
      <p>{message(props.view)}</p>
      <Show when={props.view.kind === "all"}>
        <Button variant="primary" onClick={() => props.onAdd()}>
          Add a download
        </Button>
      </Show>
      <Show when={props.view.kind === "state" && props.view.state === "downloading" && props.hasPaused}>
        <Button onClick={() => props.onResumeAll()}>Resume all</Button>
      </Show>
    </div>
  );
}
