import { Menu, type MenuAnchor } from "../components";
import type { JobAction, QueueChoice } from "./actions";
import { createJobMenu } from "./menuActions";
import type { Row } from "./table";

export interface JobMenuProps {
  /** The selected jobs the menu is about. */
  rows: readonly Row[];
  queues: readonly QueueChoice[];
  /** The engine is away: only file actions are listed. */
  isDimmed: boolean;
  /** `null` while closed. */
  anchor: MenuAnchor | null;
  onAction: (action: JobAction, ids: string[], queue?: string) => void;
  onClose: () => void;
}

/** The context menu of the selected jobs (FEATURES §5 "Context menu"). */
export function JobMenu(props: JobMenuProps) {
  const actions = createJobMenu({ rows: () => props.rows, queues: () => props.queues, isDimmed: () => props.isDimmed, onAction: (action, ids, queue) => props.onAction(action, ids, queue) });
  return <Menu label="Download actions" anchor={actions.groups().length === 0 ? null : props.anchor} groups={actions.groups()} onSelect={actions.select} onClose={props.onClose} />;
}
