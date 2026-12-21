import { createMemo } from "solid-js";

import { Menu, type MenuAnchor } from "../components";
import { type JobAction, menuGroups, type QueueChoice } from "./actions";
import { menuModel } from "./menuItems";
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
  const model = createMemo(() => menuModel(menuGroups(props.rows, props.isDimmed, props.queues)));
  const select = (id: string) => {
    const choice = model().choices.get(id);
    if (choice !== undefined) {
      props.onAction(choice.action, choice.ids, choice.queue);
    }
  };
  return <Menu label="Download actions" anchor={model().groups.length === 0 ? null : props.anchor} groups={model().groups} onSelect={select} onClose={props.onClose} />;
}
