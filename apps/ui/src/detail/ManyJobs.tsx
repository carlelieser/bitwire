import { Index, Show } from "solid-js";

import { ProgressBar } from "../components";
import { message } from "../i18n";
import type { JobAction, QueueChoice } from "../jobs/actions";
import { formatSize, percent, type SizeBase, viewLabel } from "../jobs/format";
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
      <h2>{message("detail-many-selected", { count: countFormat.format(props.rows.length) })}</h2>
      <section aria-label={message("detail-many-label")}>
        <Show when={all().totalBytes !== undefined}>
          <ProgressBar label={message("detail-many-label")} value={percent(all()) ?? 100} />
        </Show>
        <p class="detail-progress numeric">{amount()}</p>
      </section>
      <dl class="detail-list">
        <Index each={all().states}>
          {(group) => (
            <>
              <dt>{viewLabel(group().state)}</dt>
              <dd class="numeric">{group().count}</dd>
            </>
          )}
        </Index>
      </dl>
      <ActionBar groups={actions.groups()} onSelect={actions.select} />
    </div>
  );
}
