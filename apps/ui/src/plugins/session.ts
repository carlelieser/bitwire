// One open plugin form as a state machine (PLUGINS §7, §7.5): its values,
// option sources, a send or a button under way, and what happens when the
// plugin changes underneath it. The sheet only draws `view` and calls in.

import type { Scheduler } from "../engine/scheduler";
import { type Effect, effectsOf } from "./effects";
import { blockingProblems, carryOver, edit, pluginValues, refused, sentValues, shownFields, type FormState, submitted } from "./form";
import type { PluginGateway } from "./gateway";
import { OptionsLoader, type OptionsState } from "./options";
import { type InvokeFailure, invokeFailure } from "./refusal";
import type { Field, FieldValue } from "./schema";

/** What is under way: nothing, a send, or a button's action. */
export type Pending = { kind: "none" } | { kind: "send" } | { kind: "button"; fieldId: string };

/** `disabled`: turned off while open; `removed`: uninstalled; `refused`: updated to a description that fails its check. Only `open` can send. */
export type Availability = "open" | "disabled" | "removed" | "refused";

export interface FormView {
  form: FormState;
  /** Option sources' states by field id. */
  options: ReadonlyMap<string, OptionsState>;
  pending: Pending;
  /** The last send's or button's failure, other than refused values, until the next one. */
  failure?: InvokeFailure;
  availability: Availability;
}

export interface FormSessionDeps {
  gateway: Pick<PluginGateway, "options" | "invoke">;
  scheduler: Scheduler;
  pluginId: string;
  /** Where the form is, which its option sources are told. */
  surface: "settings" | "form";
  form: FormState;
  /** The jobs a button's action is about. */
  jobIds: readonly string[];
  /** What sending does; resolves with the raw effects to perform, or none. */
  send: (values: Record<string, unknown>) => Promise<unknown[] | undefined>;
  /** Effects of a send or a button, in order. */
  onEffects: (effects: Effect[]) => void;
  /** The send was accepted: the sheet closes. */
  onSent: () => void;
}

const sourceIds = (fields: readonly Field[]) => fields.filter((field) => "options" in field && field.options.kind === "source").map((field) => field.id);

export class FormSession {
  private state: FormView;
  private readonly listeners = new Set<() => void>();
  private readonly options: OptionsLoader;
  /** Counts calls, so an answer to one that was dropped is ignored. */
  private call = 0;

  constructor(private readonly deps: FormSessionDeps) {
    this.state = { form: deps.form, options: new Map(), pending: { kind: "none" }, availability: "open" };
    this.options = new OptionsLoader({ ...deps, onChange: (fieldId, state) => this.set({ options: new Map([...this.state.options, [fieldId, state]]) }) });
    this.askOptions();
  }

  get view(): FormView {
    return this.state;
  }

  subscribe(listener: () => void): () => void {
    this.listeners.add(listener);
    return () => this.listeners.delete(listener);
  }

  private set(change: Partial<FormView>): void {
    this.state = { ...this.state, ...change };
    this.listeners.forEach((listener) => listener());
  }

  private askOptions(): void {
    const shown = shownFields(this.state.form).map((field) => field.id);
    this.options.show(sourceIds(this.state.form.fields).filter((id) => shown.includes(id)), pluginValues(this.state.form));
  }

  private get canCall(): boolean {
    return this.state.pending.kind === "none" && this.state.availability === "open";
  }

  edit(fieldId: string, value: FieldValue): void {
    this.set({ form: edit(this.state.form, fieldId, value) });
    this.askOptions();
  }

  retryOptions(fieldId: string): void {
    this.options.retry(fieldId);
  }

  private loadedChoices() {
    return new Map([...this.state.options].flatMap(([id, state]) => (state.kind === "loaded" ? [[id, state.choices] as const] : [])));
  }

  /**
   * Sends the form once the client's own checks pass, but for saved values
   * left as they were, which are not sent; one send at a time.
   * `confirm` is asked only after they pass, and sends when it calls `send`,
   * as when saving would let the plugin reach a new host.
   */
  submit(confirm: (send: () => void) => void = (send) => send()): void {
    if (!this.canCall) {
      return;
    }
    const form = submitted(this.state.form);
    const hasProblems = blockingProblems(form, this.loadedChoices()).size > 0;
    this.set({ form, failure: undefined });
    if (!hasProblems) {
      confirm(() => this.send());
    }
  }

  private send(): void {
    if (!this.canCall) {
      return;
    }
    this.set({ pending: { kind: "send" } });
    this.settle(this.deps.send(sentValues(this.state.form, this.loadedChoices())), true);
  }

  /** Runs a `button` field's action with the form's values now (PLUGINS §7.2). */
  press(fieldId: string): void {
    const field = this.state.form.fields.find((candidate) => candidate.id === fieldId);
    if (field?.type !== "button" || !this.canCall) {
      return;
    }
    this.set({ pending: { kind: "button", fieldId }, failure: undefined });
    const call = this.deps.gateway.invoke({ id: this.deps.pluginId, actionId: field.action, jobIds: [...this.deps.jobIds], values: pluginValues(this.state.form) });
    this.settle(
      call.then((answer) => answer.effects),
      false,
    );
  }

  private settle(call: Promise<unknown[] | undefined>, isSend: boolean): void {
    const mine = ++this.call;
    const isCurrent = () => mine === this.call;
    call.then(
      (effects) => isCurrent() && this.succeed(effects, isSend),
      (error: unknown) => isCurrent() && this.fail(invokeFailure(error, this.state.form.fields.map((field) => field.id))),
    );
  }

  private succeed(effects: unknown[] | undefined, isSend: boolean): void {
    this.set({ pending: { kind: "none" } });
    this.deps.onEffects(effectsOf(effects ?? []));
    if (isSend) {
      this.close();
      this.deps.onSent();
    }
  }

  private fail(failure: InvokeFailure): void {
    const form = failure.kind === "fields" ? refused(this.state.form, failure.refusals) : this.state.form;
    this.set({ pending: { kind: "none" }, form, failure: failure.kind === "fields" ? undefined : failure });
  }

  /**
   * The plugin was turned off or on, removed, or updated: with the new
   * description's fields, or without any when that description was refused.
   * A removed or refused form never opens again; an update leaves a form
   * that is turned off as it is.
   */
  pluginChanged(change: "enabled" | "disabled" | "uninstalled" | "updated", fields?: readonly Field[]): void {
    const isFinal = this.state.availability === "removed" || this.state.availability === "refused";
    if (isFinal) {
      return;
    }
    if (change === "uninstalled" || change === "disabled") {
      this.drop();
      this.set({ availability: change === "uninstalled" ? "removed" : "disabled" });
    } else if (change === "updated") {
      this.updated(fields);
    } else if (this.state.availability === "disabled") {
      this.set({ availability: "open" });
    }
  }

  private updated(fields: readonly Field[] | undefined): void {
    if (fields === undefined) {
      this.drop();
      this.options.stop();
      this.set({ availability: "refused" });
      return;
    }
    this.set({ form: carryOver(this.state.form, fields) });
    this.askOptions();
  }

  /** What is under way is no longer waited for. */
  private drop(): void {
    this.call += 1;
    this.set({ pending: { kind: "none" } });
  }

  /** The sheet closed: nothing still to come is applied. */
  close(): void {
    this.call += 1;
    this.options.stop();
  }
}
