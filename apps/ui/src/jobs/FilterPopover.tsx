// The Filter button and its popover (FEATURES §5 "Job list"): the F-3.4
// filters, applied as they are set, with a count on the button.

import { ListFilter } from "lucide-solid";
import { createSignal } from "solid-js";

import { Button, Popover } from "../components";
import { DateField, QueueField, SizeField, StateField } from "./FilterFields";
import { isUnfiltered, type JobFilters, type ResolvedFilters } from "./filters";
import "./filter.css";

export interface FilterPopoverProps {
  filters: JobFilters;
  resolved: ResolvedFilters;
  queues: ReadonlyMap<string, string>;
  onChange: (filters: JobFilters) => void;
  onClear: () => void;
}

/** "Filter", or "Filter · 2" with two filters in force. */
export function filterLabel(count: number): string {
  return count === 0 ? "Filter" : `Filter · ${count}`;
}

export function FilterPopover(props: FilterPopoverProps) {
  const [isOpen, setOpen] = createSignal(false);
  const fields = () => ({ filters: props.filters, onChange: props.onChange });
  return (
    <Popover
      label="Filter downloads"
      isOpen={isOpen()}
      onOpenChange={setOpen}
      placement="bottom-end"
      triggerClass={props.resolved.count === 0 ? "bw-button filter-button" : "bw-button filter-button filter-active"}
      trigger={
        <>
          <ListFilter size={16} stroke-width={1.75} aria-hidden={true} />
          {filterLabel(props.resolved.count)}
        </>
      }
    >
      <div class="filter-panel">
        <StateField {...fields()} />
        {props.queues.size > 0 ? <QueueField {...fields()} queues={props.queues} /> : null}
        <DateField {...fields()} problems={props.resolved.problems} />
        <SizeField {...fields()} problems={props.resolved.problems} />
        <div class="filter-footer">
          <Button disabled={isUnfiltered(props.filters)} onClick={props.onClear}>
            Clear
          </Button>
        </div>
      </div>
    </Popover>
  );
}
