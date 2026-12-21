import { Menu, type MenuAnchor } from "../components";
import { ACTION_LABELS, type JobAction, menuGroups } from "./actions";
import type { Row } from "./table";

export interface JobMenuProps {
  /** The selected jobs the menu is about. */
  rows: readonly Row[];
  /** The engine is away: only file actions are listed. */
  isDimmed: boolean;
  /** `null` while closed. */
  anchor: MenuAnchor | null;
  onAction: (action: JobAction, ids: string[]) => void;
  onClose: () => void;
}

/** The context menu of the selected jobs (FEATURES §5 "Context menu"). */
export function JobMenu(props: JobMenuProps) {
  const groups = () => menuGroups(props.rows, props.isDimmed);
  const select = (id: string) => {
    const entry = groups().flat().find((one) => one.action === id);
    if (entry !== undefined) {
      props.onAction(entry.action, entry.ids);
    }
  };
  const items = () => groups().map((group) => group.map((entry) => ({ id: entry.action, label: ACTION_LABELS[entry.action] })));
  return <Menu label="Download actions" anchor={groups().length === 0 ? null : props.anchor} groups={items()} onSelect={select} onClose={props.onClose} />;
}
