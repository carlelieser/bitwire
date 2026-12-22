import type { JobState, JobView } from "../engine/rpc.gen";

export const ALL_JOB_STATES: readonly JobState[] = ["queued", "starting", "resolving", "active", "waiting", "verifying", "post_processing", "complete", "failed", "paused"];

export function job(id: string, overrides: Partial<JobView> = {}): JobView {
  return { id, queue: "q1", name: `${id}.iso`, input: `https://example.com/${id}.iso`, state: "queued", completedBytes: 0, createdAt: Number(id.slice(1)), position: 0, category: "disk_images", isCategoryChosen: false, conflict: "rename", ...overrides };
}
