import { Plus } from "lucide-solid";

import { Button } from "../components";

const countFormat = new Intl.NumberFormat();

/** The view's name and job count, and the Add button (FEATURES §5 "Job list"). */
export function ViewTitle(props: { name: string; count: number | undefined; onAdd: () => void }) {
  return (
    <header class="job-list-title">
      <h1>{props.name}</h1>
      {props.count === undefined ? null : <span class="count numeric">· {countFormat.format(props.count)}</span>}
      <Button onClick={() => props.onAdd()}>
        <Plus size={16} stroke-width={1.75} aria-hidden={true} />
        Add
      </Button>
    </header>
  );
}
