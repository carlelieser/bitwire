// Where moved jobs land in a queue's order.

import type { Edge } from "../engine/rpc.gen";

export interface Placement {
  to?: Edge;
  before?: string;
}

/** `order` with `moving` taken out and put at an edge or before a job; the bottom when neither is given. */
export function placed(order: readonly string[], moving: readonly string[], where: Placement): string[] {
  const rest = order.filter((id) => !moving.includes(id));
  const anchor = where.before === undefined ? -1 : rest.indexOf(where.before);
  const index = where.to === "top" ? 0 : anchor >= 0 ? anchor : rest.length;
  return [...rest.slice(0, index), ...moving, ...rest.slice(index)];
}
