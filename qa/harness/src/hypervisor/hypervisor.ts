/** A pointer position in the guest's framebuffer pixels. */
export type Point = { x: number; y: number };

export type MouseButton = "left" | "right";

/** One key of a chord, by QEMU qcode name (`ctrl`, `shift`, `a`, `ret`, `esc`, `tab`, `spc`, `delete`, …). */
export type KeyName = string;

/** How the QA harness controls one guest (ADR-0014). Every method acts on the guest only, never the host display. */
export interface Hypervisor {
  /** Puts the guest disk back at the named snapshot. The guest must be stopped. */
  revert(snapshot: string): Promise<void>;
  /** Boots the guest for a test run: host-only network, fixture server reachable. */
  start(): Promise<void>;
  /** Powers the guest off and waits for it to end, within the bound. */
  stop(boundMs: number): Promise<void>;
  /** Writes a PNG of the guest framebuffer to the path. */
  capture(path: string): Promise<void>;
  /** Presses and releases a chord, keys held in order. */
  keys(chord: KeyName[]): Promise<void>;
  /** Moves the pointer and clicks a button (left unless named). */
  click(point: Point, button?: MouseButton): Promise<void>;
  /** Brings the guest's network link up or down. */
  setLink(isUp: boolean): Promise<void>;
}
