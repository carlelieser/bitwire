// Toast state (FEATURES §5.1 "Feedback components"): at most three stacked,
// each lasting five seconds unless hovered or focused.

export const TOAST_MS = 5000;
export const MAX_TOASTS = 3;

export interface ToastSpec {
  /** The exact text from the screen's spec. */
  message: string;
  /** At most one (DESIGN §4.3). */
  action?: { label: string; onClick: () => void };
  /** A warning, as an action the engine may or may not have done (P-122); plain otherwise. */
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

  /** The oldest toast makes room when three are already showing. */
  show(spec: ToastSpec): number {
    const toast = { ...spec, id: this.nextId++ };
    for (const oldest of this.visible.slice(0, this.visible.length - MAX_TOASTS + 1)) {
      this.remove(oldest.id);
    }
    this.visible = [...this.visible, toast];
    this.countdowns.set(toast.id, { remaining: TOAST_MS, startedAt: null, handle: null, holds: new Set() });
    this.run(toast.id);
    this.notify();
    return toast.id;
  }

  /** Runs the newest showing action named `label`, as its button would; whether there was one. */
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
    this.notify();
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

/** The window's one stack; the host in `App` shows it. */
export const toasts = new ToastQueue();
