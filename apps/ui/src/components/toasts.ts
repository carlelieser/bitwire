// FEATURES §5.1 "Feedback components".

import type { Words } from "../i18n";

export const TOAST_MS = 5000;
export const MAX_TOASTS = 3;

export interface ToastSpec {
  message: Words;
  /** At most one (DESIGN §4.3). */
  action?: { label: string; onClick: () => void };
  /** For an action the engine may or may not have done. */
  severity?: "warning";
}

export interface Toast extends ToastSpec {
  id: number;
}

export type HoldReason = "pointer" | "focus";

interface Countdown {
  remaining: number;
  startedAt: number | null;
  handle: ReturnType<typeof setTimeout> | null;
  holds: Set<HoldReason>;
}

export class ToastQueue {
  private visible: Toast[] = [];
  // A toast without an action never pushes out one with an action; it waits, at most `MAX_TOASTS` of them.
  private waiting: Toast[] = [];
  /** Warnings taken off while Start failed shows, to show again once. */
  private shelved: ToastSpec[] = [];
  private countdowns = new Map<number, Countdown>();
  private listeners = new Set<() => void>();
  private nextId = 1;

  get items(): readonly Toast[] {
    return this.visible;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  show(spec: ToastSpec): number {
    const toast = { ...spec, id: this.nextId++ };
    if (this.visible.length >= MAX_TOASTS) {
      const room = this.visible.find((shown) => shown.action === undefined) ?? (spec.action === undefined ? undefined : this.visible[0]);
      if (room === undefined) {
        this.waiting = [...this.waiting, toast].slice(-MAX_TOASTS);
        return toast.id;
      }
      this.remove(room.id);
    }
    this.add(toast);
    this.notify();
    return toast.id;
  }

  runNewest(label: string): boolean {
    const toast = [...this.visible].reverse().find((candidate) => candidate.action?.label === label);
    if (toast?.action === undefined) {
      return false;
    }
    toast.action.onClick();
    this.dismiss(toast.id);
    return true;
  }

  dismiss(id: number): void {
    this.remove(id);
    this.waiting = this.waiting.filter((toast) => toast.id !== id);
    const [next, ...rest] = this.waiting;
    if (next !== undefined && this.visible.length < MAX_TOASTS) {
      this.waiting = rest;
      this.add(next);
    }
    this.notify();
  }

  /** Start failed takes warnings off to show again once when the main view returns; an expired one is not repeated. */
  shelve(): void {
    const warnings = [...this.visible, ...this.waiting].filter((toast) => toast.severity === "warning");
    this.shelved = [...this.shelved, ...warnings.map(({ id: _id, ...spec }) => spec)];
    warnings.forEach((toast) => this.dismiss(toast.id));
  }

  unshelve(): void {
    const back = this.shelved;
    this.shelved = [];
    back.forEach((spec) => this.show(spec));
  }

  hold(id: number, reason: HoldReason): void {
    const countdown = this.countdowns.get(id);
    if (countdown === undefined) {
      return;
    }
    this.stop(countdown);
    countdown.holds.add(reason);
  }

  release(id: number, reason: HoldReason): void {
    const countdown = this.countdowns.get(id);
    if (countdown === undefined) {
      return;
    }
    countdown.holds.delete(reason);
    if (countdown.holds.size === 0 && countdown.handle === null) {
      this.run(id);
    }
  }

  private add(toast: Toast): void {
    this.visible = [...this.visible, toast];
    this.countdowns.set(toast.id, { remaining: TOAST_MS, startedAt: null, handle: null, holds: new Set() });
    this.run(toast.id);
  }

  private run(id: number): void {
    const countdown = this.countdowns.get(id);
    if (countdown === undefined) {
      return;
    }
    countdown.startedAt = Date.now();
    countdown.handle = setTimeout(() => this.dismiss(id), countdown.remaining);
  }

  private stop(countdown: Countdown): void {
    if (countdown.handle === null || countdown.startedAt === null) {
      return;
    }
    clearTimeout(countdown.handle);
    countdown.remaining -= Date.now() - countdown.startedAt;
    countdown.handle = null;
  }

  private remove(id: number): void {
    const countdown = this.countdowns.get(id);
    if (countdown?.handle) {
      clearTimeout(countdown.handle);
    }
    this.countdowns.delete(id);
    this.visible = this.visible.filter((toast) => toast.id !== id);
  }

  private notify(): void {
    this.listeners.forEach((listener) => listener());
  }
}

export const toasts = new ToastQueue();
