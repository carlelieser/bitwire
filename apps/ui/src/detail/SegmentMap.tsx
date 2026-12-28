import { createMemo, createSignal, Index, onCleanup, onMount, Show } from "solid-js";

import type { ConnectionView, SegmentsView } from "../engine/rpc.gen";
import { message } from "../i18n";
import type { SizeBase } from "../jobs/format";
import { formatRange } from "./model";
import { cellCapacity, cellRange, cells, type CellStatus, summary } from "./segments";

const STATUS_IDS: Record<CellStatus, string> = { done: "detail-segment-status-done", active: "detail-segment-status-active", missing: "detail-segment-status-missing", failed: "detail-segment-status-failed" };

export interface SegmentMapProps {
  segments: SegmentsView;
  connections: readonly ConnectionView[];
  sizeBase: SizeBase;
}

/** The file's blocks as one picture (DESIGN §4.4); hover tells a block's bytes. */
export function SegmentMap(props: SegmentMapProps) {
  const [width, setWidth] = createSignal(0);
  const [hovered, setHovered] = createSignal<number>();
  let frame: HTMLDivElement | undefined;
  onMount(() => {
    const observer = new ResizeObserver(() => setWidth(frame?.clientWidth ?? 0));
    if (frame !== undefined) {
      observer.observe(frame);
    }
    onCleanup(() => observer.disconnect());
  });
  const all = createMemo(() => cells(props.segments, props.connections, cellCapacity(width())));
  const tooltip = () => {
    const index = hovered();
    const status = index === undefined ? undefined : all()[index];
    if (index === undefined || status === undefined) {
      return undefined;
    }
    const [start, end] = cellRange(index, all().length, props.segments.size ?? 0);
    return `${formatRange(start, end, props.sizeBase)} · ${message(STATUS_IDS[status])}`;
  };
  const onMouseOver = (event: MouseEvent) => {
    const index = event.target instanceof HTMLElement ? event.target.dataset["index"] : undefined;
    setHovered(index === undefined ? undefined : Number(index));
  };
  return (
    <div ref={(element) => (frame = element)}>
      <Show when={(props.segments.size ?? 0) > 0} fallback={<p class="detail-muted">{message("detail-segment-shown-when-size-known")}</p>}>
        <div class="segment-map" role="img" aria-label={summary(all())} title={tooltip()} onMouseOver={onMouseOver}>
          <Index each={all()}>{(status, index) => <span data-index={index} data-status={status()} />}</Index>
        </div>
      </Show>
    </div>
  );
}
