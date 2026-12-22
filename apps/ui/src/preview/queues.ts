// The queues the preview starts with: the default, two busy ones, and one paused.

import type { QueueView } from "../engine/rpc.gen";

export const QUEUE_DEFAULT = "q-default";
export const QUEUE_WORK = "q-work";
export const QUEUE_NIGHT = "q-night";
export const QUEUE_MEDIA = "q-media";

export function sampleQueues(): QueueView[] {
  return [
    { id: QUEUE_DEFAULT, name: "Default", isDefault: true, isPaused: false, maxActive: 3 },
    { id: QUEUE_WORK, name: "Work", directory: "/Users/preview/Work", isDefault: false, isPaused: false, maxActive: 2, downloadLimit: 5_000_000 },
    { id: QUEUE_MEDIA, name: "Media", directory: "/Volumes/Media", isDefault: false, isPaused: false, maxActive: 4 },
    { id: QUEUE_NIGHT, name: "Overnight", isDefault: false, isPaused: true, maxActive: 1, downloadLimit: 1_500_000 },
  ];
}
