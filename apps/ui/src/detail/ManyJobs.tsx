import { Index, Show } from "solid-js";

import { ProgressBar } from "../components";
import type { JobAction, QueueChoice } from "../jobs/actions";
import { formatSize, percent, type SizeBase, VIEW_LABELS } from "../jobs/format";
import { createJobMenu } from "../jobs/menuActions";
import type { Row } from "../jobs/table";
import { ActionBar } from "./ActionBar";
import { combine } from "./model";

const countFormat = new Intl.NumberFormat();

export interface ManyJobsProps {
  rows: readonly Row[];
  queues: readonly QueueChoice[];
  sizeBase: SizeBase;
  isDisabled: boolean;
  onAction: (action: JobAction, ids: string[], queue?: string) => void;
}

/** Two or more selected jobs: what they add up to, and what can be done to them. */
export function ManyJobs(props: ManyJobsProps) {
  const all = () => combine(props.rows);
  const amount = () => {
    const { completedBytes, totalBytes } = all();
    const completed = formatSize(completedBytes, props.sizeBase);
    return totalBytes === undefined ? completed : `${completed} of ${formatSize(totalBytes, props.sizeBase)}`;
  };
  const actions = createJobMenu({ rows: () => props.rows, queues: () => props.queues, isDimmed: () => props.isDisabled, onAction: (action, ids, queue) => props.onAction(action, ids, queue) });
  return (
    <div class="detail-many">
      <h2>{countFormat.format(props.rows.length)} selected</h2>
      <section aria-label="Combined progress">
        <Show when={all().totalBytes !== undefined}>
          <ProgressBar label="Combined progress" value={percent(all()) ?? 100} />
        </Show>
        <p class="detail-progress numeric">{amount()}</p>
      </section>
      <dl class="detail-list">
        <Index each={all().states}>
          {(group) => (
            <>
              <dt>{VIEW_LABELS[group().state]}</dt>
              <dd class="numeric">{group().count}</dd>
            </>
          )}
        </Index>
      </dl>
      <ActionBar groups={actions.groups()} onSelect={actions.select} />
    </div>
  );
}
