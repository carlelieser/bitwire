// The fake engine's request options: checked as `job.add`, `job.probe`, and
// `job.update` check them, each entry's own in place of the shared ones,
// and kept only as `job.get` shows them, so no value is ever held.

import type { AddInput, AddOptions, ErrorField, OptionsChange, RequestParams, RequestView } from "../engine/rpc.gen";
import { SLOW_REQUEST_MS } from "./jobs";
import { Refusal, type Values, check, checkCappedLimit, checkConnections, checkDownloadLimit, referrerOf } from "./requestRules";

/** What one job of a `job.add` takes: its request view and its own limits. */
export interface Planned {
  request?: RequestView;
  maxConnections?: number;
  downloadLimit?: number;
}

/** A job's own limits. */
type Limits = Pick<Planned, "maxConnections" | "downloadLimit">;

/** Runs `step`, placing a refusal's path under `prefix`. */
function within<T>(prefix: string | undefined, step: () => T): T {
  try {
    return step();
  } catch (error) {
    throw error instanceof Refusal ? error.toError(prefix) : error;
  }
}

function valuesOf(params: RequestParams): Values {
  return {
    headers: params.headers ?? [],
    ...(params.cookies === undefined ? {} : { cookies: params.cookies }),
    ...(params.userAgent === undefined ? {} : { userAgent: params.userAgent }),
    ...(params.referrer === undefined ? {} : { referrer: referrerOf(params.referrer) }),
  };
}

/** A field of `change`: kept when absent, removed when `null`. */
function replaced<T>(current: T | undefined, given: T | null | undefined): T | undefined {
  return given === undefined ? current : (given ?? undefined);
}

function changed(values: Values, change: OptionsChange): Values {
  const referrer = change.referrer === undefined || change.referrer === null ? change.referrer : referrerOf(change.referrer);
  const merged = {
    headers: change.headers ?? values.headers,
    cookies: replaced(values.cookies, change.cookies),
    userAgent: replaced(values.userAgent, change.userAgent),
    referrer: replaced(values.referrer, referrer),
  };
  return Object.fromEntries(Object.entries(merged).filter(([, value]) => value !== undefined)) as unknown as Values;
}

/** The new values of `change` alone, checked before anything changes. */
function checkChange(change: OptionsChange): void {
  check(changed({ headers: [] }, change));
  checkConnections(change.maxConnections);
  checkDownloadLimit(change.downloadLimit);
}

function cookieNames(cookies: string): RequestView["cookies"] {
  const pairs = cookies
    .split(";")
    .map((pair) => pair.trim())
    .filter((pair) => pair.length > 0);
  const names = pairs.flatMap((pair) => {
    const name = pair.split("=", 1)[0]?.trim() ?? "";
    return pair.includes("=") && name.length > 0 ? [name] : [];
  });
  return { count: pairs.length, names };
}

/** `job.get`'s view of `values`: names and counts, and the referrer's origin alone. */
function viewOf(values: Values): RequestView | undefined {
  const view: RequestView = {
    ...(values.userAgent === undefined ? {} : { userAgent: values.userAgent }),
    ...(values.referrer === undefined ? {} : { referrerOrigin: new URL(values.referrer).origin }),
    ...(values.headers.length === 0 ? {} : { headerNames: values.headers.map((header) => header.name) }),
    ...(values.cookies === undefined ? {} : { cookies: cookieNames(values.cookies) }),
  };
  return Object.keys(view).length === 0 ? undefined : view;
}

/** `job.probe`'s options, refused as the engine refuses them. */
export function checkProbe(options: RequestParams | undefined): void {
  within("options", () => check(valuesOf(options ?? {})));
}

/** The options bound to one origin, in the order the engine checks them. */
const SECRETS: readonly (readonly [ErrorField, (options: AddOptions) => boolean, (own: OptionsChange) => boolean])[] = [
  ["cookies", (options) => options.cookies !== undefined, (own) => own.cookies !== undefined],
  ["headers", (options) => (options.headers?.length ?? 0) > 0, (own) => own.headers !== undefined],
];

const ownOf = (input: AddInput): OptionsChange | undefined => (typeof input === "string" ? undefined : input.options);
const inputOf = (input: AddInput): string => (typeof input === "string" ? input : input.input);

/** A link's origin; anything without one is its own. */
function originOf(input: string): string | symbol {
  const origin = URL.parse(input)?.origin;
  return origin === undefined || origin === "null" ? Symbol(input) : origin;
}

/** Refuses shared cookies or headers that inputs of more than one origin would take. */
function checkOrigins(inputs: readonly AddInput[], options: AddOptions): void {
  for (const [field, isShared, isReplaced] of SECRETS) {
    const inheriting = inputs.filter((input) => isShared(options) && !isReplaced(ownOf(input) ?? {}));
    if (new Set(inheriting.map((input) => originOf(inputOf(input)))).size > 1) {
      throw new Refusal(field, field, `the shared ${field} would reach more than one site; give each input its own`);
    }
  }
}

/** Refuses `to` as a job's new link when it is on another origin than `from` while the job holds secrets, as `job.refreshSource` does. */
export function checkMoved(view: RequestView | undefined, from: string, to: string): void {
  const held = view?.cookies === undefined ? (view?.headerNames === undefined ? undefined : "headers") : "cookies";
  if (held === undefined || originOf(from) === originOf(to)) {
    return;
  }
  throw new Refusal(held, held, `the job's saved ${held} go only to the site they were given for; clear them with job.update before giving a link on another site`).toError();
}

function planned(values: Values, limits: Limits): Planned {
  const request = viewOf(values);
  const { maxConnections, downloadLimit } = limits;
  return { ...(request === undefined ? {} : { request }), ...(maxConnections === undefined ? {} : { maxConnections }), ...(downloadLimit === undefined ? {} : { downloadLimit }) };
}

/** What each input of a `job.add` takes, or the refusal the engine would send for the first it refuses. */
export function planAdd(inputs: readonly AddInput[], options: AddOptions = {}): Planned[] {
  const shared = within("options", () => {
    const values = valuesOf(options);
    check(values);
    checkConnections(options.maxConnections);
    checkDownloadLimit(options.downloadLimit);
    checkOrigins(inputs, options);
    return values;
  });
  return inputs.map((input, index) =>
    within(`inputs[${index}].options`, () => {
      const own = ownOf(input);
      if (own === undefined) {
        return planned(shared, { maxConnections: options.maxConnections, downloadLimit: options.downloadLimit });
      }
      checkChange(own);
      checkCappedLimit(inputOf(input), own.downloadLimit);
      const values = changed(shared, own);
      check(values);
      return planned(values, { maxConnections: replaced(options.maxConnections, own.maxConnections), downloadLimit: replaced(options.downloadLimit, own.downloadLimit) });
    }),
  );
}

/** Refuses `job.update`'s request options and limits as the engine does, before anything changes. */
export function checkUpdate(change: OptionsChange): void {
  within(undefined, () => checkChange(change));
}

/** A job's view after `job.update`'s `change`; the fake keeps no values, so a kept option keeps its names. */
export function updatedView(current: RequestView | undefined, change: OptionsChange): RequestView | undefined {
  checkUpdate(change);
  const values = changed({ headers: [] }, change);
  const fresh = viewOf(values) ?? {};
  const keep = <Key extends keyof RequestView>(key: Key, given: unknown) => (given === undefined ? current?.[key] : fresh[key]);
  const view: RequestView = {
    userAgent: keep("userAgent", change.userAgent),
    referrerOrigin: keep("referrerOrigin", change.referrer),
    headerNames: keep("headerNames", change.headers),
    cookies: keep("cookies", change.cookies),
  } as RequestView;
  const shown = Object.fromEntries(Object.entries(view).filter(([, value]) => value !== undefined)) as RequestView;
  return Object.keys(shown).length === 0 ? undefined : shown;
}

/** Jobs whose reads of their request options answer late, as a keychain that takes a while does. */
export class SlowRequestReads {
  private readonly slow: ReadonlySet<string>;

  constructor(ids: readonly string[] = []) {
    this.slow = new Set(ids);
  }

  /** Answers when the options can be read: `SLOW_REQUEST_MS` for a slow job, on each visit to it. */
  async ready(id: string): Promise<void> {
    if (this.slow.has(id)) {
      await new Promise((resolve) => setTimeout(resolve, SLOW_REQUEST_MS));
    }
  }
}
