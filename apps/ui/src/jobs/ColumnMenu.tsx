import { Menu, type MenuAnchor } from "../components";
import { message } from "../i18n";
import type { ColumnState } from "./columnState";
import { columnChoice, columnMenuGroups } from "./columnChoices";

export function ColumnMenu(props: { columns: ColumnState; anchor: MenuAnchor | null; onClose: () => void }) {
  const select = (id: string) => {
    const choice = columnChoice(id);
    if (choice.type === "reset") {
      props.columns.reset();
    } else {
      props.columns.toggle(choice.key);
    }
  };
  return <Menu label={message("jobs-columns")} anchor={props.anchor} groups={columnMenuGroups(props.columns.layout())} onSelect={select} onClose={props.onClose} />;
}
