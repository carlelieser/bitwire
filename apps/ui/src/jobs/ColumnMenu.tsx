import { Menu, type MenuAnchor } from "../components";
import type { ColumnState } from "./columnState";
import { columnChoice, columnMenuGroups } from "./columnChoices";

/** The header's context menu (FEATURES §5 "Job list"): columns on and off, and Reset columns. */
export function ColumnMenu(props: { columns: ColumnState; anchor: MenuAnchor | null; onClose: () => void }) {
  const select = (id: string) => {
    const choice = columnChoice(id);
    if (choice.type === "reset") {
      props.columns.reset();
    } else {
      props.columns.toggle(choice.key);
    }
  };
  return <Menu label="Columns" anchor={props.anchor} groups={columnMenuGroups(props.columns.layout())} onSelect={select} onClose={props.onClose} />;
}
