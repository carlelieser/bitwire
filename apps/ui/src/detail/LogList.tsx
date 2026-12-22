// The Log tab's entries: a list that follows new ones while you are at the
// bottom, and offers Jump to latest once you scroll up.

import { ArrowDown } from "lucide-solid";
import { createEffect, createSignal, For, on, onMount, Show } from "solid-js";

import { Button } from "../components";
import type { LogEntryView } from "../engine/rpc.gen";
import { createFollower } from "./follow";
import { LEVEL_ICONS } from "./logIcons";
import { dayHeader, LEVEL_NAMES } from "./logModel";
import { clockTime, describe, EARLIER_REMOVED, type Wording } from "./logWording";

export interface LogListProps {
  /** The job the entries belong to; a new one starts at its latest entry. */
  jobId: string;
  entries: readonly LogEntryView[];
  hasEarlier: boolean;
  wording: Wording;
  /** Said when there is nothing to list. */
  emptyText: string | undefined;
  /** What a screen reader hears of the entries that just arrived. */
  announcement: string;
  /** The first read has not answered. */
  isBusy: boolean;
}

export function LogList(props: LogListProps) {
  let scroller!: HTMLDivElement;
  let follower!: ReturnType<typeof createFollower>;
  const [isFollowing, setFollowing] = createSignal(true);
  onMount(() => {
    follower = createFollower(scroller, setFollowing);
    follower.jump();
  });
  createEffect(on(() => props.entries, () => follower.changed(), { defer: true }));
  createEffect(on(() => props.jobId, () => follower.jump(), { defer: true }));
  const jump = () => {
    follower.jump();
    scroller.focus();
  };
  return (
    <div class="log-frame">
      <div ref={scroller} class="log-scroll" role="region" aria-label="Log entries" aria-busy={props.isBusy} tabIndex={0} onScroll={() => follower.scrolled()}>
        <Show when={props.hasEarlier || props.entries.length > 0}>
          <ol class="log-list">
            <Show when={props.hasEarlier}>
              <li class="log-note">{EARLIER_REMOVED}</li>
            </Show>
            <For each={props.entries}>{(entry, index) => <Entry entry={entry} previous={props.entries[index() - 1]} wording={props.wording} />}</For>
          </ol>
        </Show>
        <Show when={props.emptyText}>{(text) => <p class="detail-muted">{text()}</p>}</Show>
      </div>
      <Show when={!isFollowing()}>
        <div class="log-jump">
          <Button onClick={jump}>
            <ArrowDown size={16} stroke-width={1.75} aria-hidden={true} />
            Jump to latest
          </Button>
        </div>
      </Show>
      <p class="log-announcement" role="status">
        {props.announcement}
      </p>
    </div>
  );
}

function Entry(props: { entry: LogEntryView; previous: LogEntryView | undefined; wording: Wording }) {
  const header = () => dayHeader(props.previous, props.entry, props.wording);
  const Icon = LEVEL_ICONS[props.entry.level];
  return (
    <>
      <Show when={header()}>
        {(label) => (
          <li class="log-day">
            <h3>{label()}</h3>
          </li>
        )}
      </Show>
      <li class="log-entry" data-level={props.entry.level}>
        <time class="log-time" datetime={new Date(props.entry.at * 1000).toISOString()}>
          {clockTime(props.entry.at, props.wording.zone)}
        </time>
        <Icon size={16} stroke-width={1.75} aria-hidden={true} />
        <span class="log-message">
          <span class="log-level-word">{LEVEL_NAMES[props.entry.level]}: </span>
          {describe(props.entry, props.wording)}
        </span>
      </li>
    </>
  );
}
