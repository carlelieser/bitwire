import { For, Index, Show } from "solid-js";

import { Button, ProgressBar } from "../components";
import { ACTION_LABELS } from "../jobs/actions";
import { applicable, type Command } from "../jobs/commands";
import { formatSize, percent, type SizeBase, VIEW_LABELS } from "../jobs/format";
import type { Row } from "../jobs/table";
import { combine } from "./model";

/** What the pane of several selected jobs is given. */
export interface ManyJobsProps {
  /** The rows the list holds of the selected jobs: what the totals and the buttons are drawn from. */
  rows: readonly Row[];
  /** How many jobs are selected, rows held or not. */
  count: number;
  /** Runs a command on every selected job's row, read from the engine where the list holds none. */
  withSelected: (run: (rows: readonly Row[]) => void) => void;
  sizeBase: SizeBase;
  isDisabled: boolean;
  onCommand: (command: Command, ids: string[]) => void;
}

/** Two or more selected jobs: what they add up to, and what can be done to every one of them. */
export function ManyJobs(props: ManyJobsProps) {
  const all = () => combine(props.rows);
  const amount = () => {
    const { completedBytes, totalBytes } = all();
    const completed = formatSize(completedBytes, props.sizeBase);
    return totalBytes === undefined ? completed : `${completed} of ${formatSize(totalBytes, props.sizeBase)}`;
  };
  /** Plain strings, so a refresh keeps the same buttons and their focus. */
  const commands = () => applicable(props.rows).map((action) => action.command);
  const run = (command: Command) =>
    props.withSelected((rows) => {
      const ids = applicable(rows).find((action) => action.command === command)?.ids ?? [];
      props.onCommand(command, ids);
    });
  return (
    <div class="detail-many">
      <h2>{props.count} selected</h2>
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
      <div class="actions">
        <For each={commands()}>{(command) => <Button disabled={props.isDisabled} onClick={() => run(command)}>{ACTION_LABELS[command]}</Button>}</For>
      </div>
    </div>
  );
}
