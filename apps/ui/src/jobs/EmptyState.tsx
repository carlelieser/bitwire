// A view with no jobs says why (FEATURES §5 "Empty states").

import { Download } from "lucide-solid";
import { For, Show } from "solid-js";

import { Button } from "../components";
import type { View } from "../sidebar/views";
import { addKey, type EmptyAction, emptyContent, pasteHint } from "./empty";

export interface EmptyStateProps {
  view: View;
  hasPaused: boolean;
  hasHadJobs: boolean;
  isMac: boolean;
  /** `queue` preselects that queue in the add dialog. */
  onAdd: (queue?: string) => void;
  onResumeAll: () => void;
}

export function EmptyState(props: EmptyStateProps) {
  const content = () => emptyContent(props.view, { hasPaused: props.hasPaused, hasHadJobs: props.hasHadJobs });
  return (
    <div class="empty-state">
      <Download size={20} stroke-width={1.75} aria-hidden={true} />
      <p>{content().message}</p>
      <For each={content().actions}>{(action) => <ActionButton {...props} action={action} />}</For>
      <Show when={content().hasPasteHint}>
        <p class="empty-hint">{pasteHint(props.isMac)}</p>
      </Show>
    </div>
  );
}

function ActionButton(props: EmptyStateProps & { action: EmptyAction }) {
  const queue = () => (props.view.kind === "queue" ? props.view.id : undefined);
  switch (props.action) {
    case "add":
      return (
        <Button variant="primary" onClick={() => props.onAdd()}>
          Add download <kbd class="empty-key">{addKey(props.isMac)}</kbd>
        </Button>
      );
    case "addToQueue":
      return (
        <Button variant="primary" onClick={() => props.onAdd(queue())}>
          Add download
        </Button>
      );
    case "resumeAll":
      return <Button onClick={() => props.onResumeAll()}>Resume all</Button>;
  }
}
