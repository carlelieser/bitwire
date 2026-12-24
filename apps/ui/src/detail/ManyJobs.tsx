import { For, Index, Show } from "solid-js";

import { Button, ProgressBar } from "../components";
import { ACTION_LABELS, sizeLimit } from "../jobs/actions";
import { OVER_CAP_NOTE } from "../jobs/byId";
import { applicable, type Command } from "../jobs/commands";
import { formatSize, percent, type SizeBase, VIEW_LABELS } from "../jobs/format";
import type { Row } from "../jobs/table";
import { combine } from "./model";

const NOTE_ID = "detail-many-note";

/** Two or more selected jobs: what they add up to, and what can be done to them. */
export function ManyJobs(props: { rows: readonly Row[]; sizeBase: SizeBase; isDisabled: boolean; onCommand: (command: Command, ids: string[]) => void }) {
  const all = () => combine(props.rows);
  const amount = () => {
    const { completedBytes, totalBytes } = all();
    const completed = formatSize(completedBytes, props.sizeBase);
    return totalBytes === undefined ? completed : `${completed} of ${formatSize(totalBytes, props.sizeBase)}`;
  };
  /** Plain strings, so a refresh keeps the same buttons and their focus. */
  const commands = () => applicable(props.rows).map((action) => action.command);
  const run = (command: Command) => {
    const ids = applicable(props.rows).find((action) => action.command === command)?.ids ?? [];
    props.onCommand(command, ids);
  };
  return (
    <div class="detail-many">
      <h2>{props.rows.length} selected</h2>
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
        <For each={commands()}>
          {(command) => (
            <Button disabled={props.isDisabled || sizeLimit(command, props.rows.length).isDisabled} hint={sizeLimit(command, props.rows.length).hint} describedBy={sizeLimit(command, props.rows.length).isDisabled ? NOTE_ID : undefined} onClick={() => run(command)}>
              {ACTION_LABELS[command]}
            </Button>
          )}
        </For>
      </div>
      <Show when={commands().some((command) => sizeLimit(command, props.rows.length).isDisabled)}>
        <p class="detail-note" id={NOTE_ID}>
          {OVER_CAP_NOTE}
        </p>
      </Show>
    </div>
  );
}
