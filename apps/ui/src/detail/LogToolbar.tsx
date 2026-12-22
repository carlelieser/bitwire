// The Log tab's toolbar: which levels show, and Copy log.

import { For } from "solid-js";

import { Button } from "../components";
import type { LogLevel } from "../engine/rpc.gen";
import { LEVEL_ICONS } from "./logIcons";
import { LEVEL_NAMES, LEVELS } from "./logModel";

export interface LogToolbarProps {
  shown: ReadonlySet<LogLevel>;
  onToggle: (level: LogLevel) => void;
  /** Nothing is shown to copy. */
  isCopyDisabled: boolean;
  onCopy: () => void;
}

export function LogToolbar(props: LogToolbarProps) {
  return (
    <div class="log-toolbar">
      <div class="log-levels" role="group" aria-label="Levels shown">
        <For each={LEVELS}>
          {(level) => {
            const Icon = LEVEL_ICONS[level];
            return (
              <button type="button" class="log-toggle" data-level={level} aria-pressed={props.shown.has(level)} onClick={() => props.onToggle(level)}>
                <Icon size={16} stroke-width={1.75} aria-hidden={true} />
                {LEVEL_NAMES[level]}
              </button>
            );
          }}
        </For>
      </div>
      <Button disabled={props.isCopyDisabled} onClick={props.onCopy}>
        Copy log
      </Button>
    </div>
  );
}
